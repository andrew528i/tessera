use std::cell::{Cell, RefCell};
use std::os::fd::OwnedFd;
use std::rc::Rc;
use std::sync::Once;
use std::time::{Duration, Instant};

use ashpd::desktop::ResponseError;
use ashpd::desktop::camera::Camera as Portal;
use futures_lite::future;
use pipewire as pw;
use pw::loop_::Timeout;
use pw::properties::properties;
use pw::spa::param::ParamType;
use pw::spa::param::format::{FormatProperties, MediaSubtype, MediaType};
use pw::spa::param::video::{VideoFormat, VideoInfoRaw};
use pw::spa::pod::{Pod, Value, object, property, serialize::PodSerializer};
use pw::spa::utils::{Direction, Fraction, Rectangle, SpaTypes};
use pw::stream::{StreamBox, StreamFlags, StreamState};
use v4l::buffer::Type;
use v4l::capability::Flags;
use v4l::io::traits::CaptureStream;
use v4l::prelude::MmapStream;
use v4l::video::Capture;
use v4l::{Device, FourCC};

use crate::camera::{Pixels, Source, Trouble, Viewer, picture};

const TICK: Duration = Duration::from_millis(100);
const FIRST_PICTURE: Duration = Duration::from_secs(8);
const LISTING: Duration = Duration::from_secs(3);
const SETTLING: Duration = Duration::from_millis(300);
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

enum Access {
    Granted(OwnedFd),
    Refused,
    Unavailable,
}

pub fn present() -> bool {
    !devices().is_empty() || future::block_on(async { Portal::new().await?.is_present().await }).unwrap_or(false)
}

pub fn watch(chosen: &str, viewer: &dyn Viewer) -> Result<(), Trouble> {
    match access() {
        Access::Refused => Err(Trouble::Refused),
        Access::Granted(remote) => match through_pipewire(remote, chosen, viewer) {
            Err(Trouble::Missing) => through_device(chosen, viewer),
            ended => ended,
        },
        Access::Unavailable => through_device(chosen, viewer),
    }
}

fn access() -> Access {
    let granted = future::block_on(async {
        let portal = Portal::new().await?;
        if !portal.is_present().await? {
            return Ok(None);
        }
        portal.request_access(Default::default()).await?.response()?;
        portal.open_pipe_wire_remote(Default::default()).await.map(Some)
    });
    match granted {
        Ok(Some(remote)) => Access::Granted(remote),
        Ok(None) => Access::Unavailable,
        Err(ashpd::Error::Response(ResponseError::Cancelled | ResponseError::Other)) => Access::Refused,
        Err(error) => {
            eprintln!("The camera portal is not available: {error}");
            Access::Unavailable
        }
    }
}

struct Node {
    id: u32,
    source: Source,
}

fn failed(error: pw::Error) -> Trouble {
    Trouble::Failed(error.to_string())
}

fn trouble(message: &str) -> Trouble {
    if message.to_lowercase().contains("busy") { Trouble::Busy } else { Trouble::Failed(message.to_owned()) }
}

fn through_pipewire(remote: OwnedFd, chosen: &str, viewer: &dyn Viewer) -> Result<(), Trouble> {
    static READY: Once = Once::new();
    READY.call_once(pw::init);
    let main = pw::main_loop::MainLoopRc::new(None).map_err(failed)?;
    let context = pw::context::ContextRc::new(&main, None).map_err(failed)?;
    let core = context.connect_fd_rc(remote, None).map_err(failed)?;
    let nodes = Rc::new(RefCell::new(Vec::<Node>::new()));
    let registry = core.get_registry().map_err(failed)?;
    let found = nodes.clone();
    let _globals = registry
        .add_listener_local()
        .global(move |global| {
            let Some(values) = global.props else {
                return;
            };
            if values.get("media.role") != Some("Camera") && values.get("media.class") != Some("Video/Source") {
                return;
            }
            let id = values.get("node.name").map_or_else(|| global.id.to_string(), str::to_owned);
            let name = values.get("node.description").or_else(|| values.get("node.nick")).unwrap_or(&id);
            let name = name.trim_end_matches(" (V4L2)").to_owned();
            found.borrow_mut().push(Node { id: global.id, source: Source { id, name } });
        })
        .register();
    let listed = Rc::new(Cell::new(false));
    let done = listed.clone();
    let _answers = core.add_listener_local().done(move |_, _| done.set(true)).register();
    core.sync(0).map_err(failed)?;
    let started = Instant::now();
    let mut settled = None;
    while started.elapsed() < LISTING && !viewer.stopped() && settled.is_none_or(|(at, _): (Instant, usize)| at.elapsed() < SETTLING) {
        main.loop_().iterate(Timeout::Finite(TICK));
        let count = nodes.borrow().len();
        if listed.get() && count > 0 && settled.is_none_or(|(_, seen)| seen != count) {
            settled = Some((Instant::now(), count));
        }
    }
    let (node, name) = {
        let nodes = nodes.borrow();
        let Some(node) = nodes.iter().find(|node| node.source.id == chosen).or_else(|| nodes.first()) else {
            return Err(Trouble::Missing);
        };
        viewer.sources(nodes.iter().map(|node| node.source.clone()).collect(), &node.source.id);
        (node.id, node.source.id.clone())
    };

    let shown = Rc::new(RefCell::new(None));
    let error = Rc::new(RefCell::new(None));
    let stream = StreamBox::new(
        &core,
        "Tessera",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Camera",
        },
    )
    .map_err(failed)?;
    let (pictures, errors) = (shown.clone(), error.clone());
    let _events = stream
        .add_local_listener_with_user_data(None::<(Pixels, usize, usize)>)
        .state_changed(move |_, _, _, state| {
            if let StreamState::Error(message) = state {
                *errors.borrow_mut() = Some(message);
            }
        })
        .param_changed(|_, format, id, param| {
            if let Some(param) = param
                && id == ParamType::Format.as_raw()
            {
                *format = negotiated(param);
            }
        })
        .process(move |stream, format| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some((pixels, width, height)) = *format else {
                return;
            };
            let planes: Option<Vec<(&[u8], usize)>> = buffer
                .datas_mut()
                .iter_mut()
                .map(|plane| {
                    let (offset, size, stride) = (plane.chunk().offset() as usize, plane.chunk().size() as usize, plane.chunk().stride());
                    let bytes: &[u8] = plane.data()?;
                    Some((bytes.get(offset..(offset + size).min(bytes.len()))?, usize::try_from(stride).unwrap_or(0)))
                })
                .collect();
            if let Some(taken) = planes.and_then(|planes| picture(pixels, width, height, &planes)) {
                *pictures.borrow_mut() = Some(taken);
            }
        })
        .register()
        .map_err(failed)?;
    let (compressed, raw) = (pod(MediaSubtype::Mjpg), pod(MediaSubtype::Raw));
    let mut formats: Vec<&Pod> = [&raw, &compressed].into_iter().filter_map(|bytes| Pod::from_bytes(bytes)).collect();
    stream.connect(Direction::Input, Some(node), StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS, &mut formats).map_err(failed)?;

    let mut last = Instant::now();
    while !viewer.stopped() {
        main.loop_().iterate(Timeout::Finite(TICK));
        if let Some(message) = error.borrow_mut().take() {
            return Err(trouble(&message));
        }
        if let Some(taken) = shown.borrow_mut().take() {
            last = Instant::now();
            viewer.show(taken);
        } else if last.elapsed() > FIRST_PICTURE {
            eprintln!("The camera {name} sent no picture");
            return Err(Trouble::Busy);
        }
    }
    Ok(())
}

fn negotiated(param: &Pod) -> Option<(Pixels, usize, usize)> {
    match pw::spa::param::format_utils::parse_format(param).ok()? {
        (MediaType::Video, MediaSubtype::Mjpg) => Some((Pixels::Jpeg, 0, 0)),
        (MediaType::Video, MediaSubtype::Raw) => {
            let mut info = VideoInfoRaw::new();
            info.parse(param).ok()?;
            let pixels = match info.format() {
                VideoFormat::YUY2 => Pixels::Yuyv,
                VideoFormat::NV12 => Pixels::Nv12,
                VideoFormat::I420 => Pixels::I420,
                VideoFormat::RGB => Pixels::Rgb,
                VideoFormat::BGR => Pixels::Bgr,
                VideoFormat::RGBx | VideoFormat::RGBA => Pixels::Rgbx,
                VideoFormat::BGRx | VideoFormat::BGRA => Pixels::Bgrx,
                VideoFormat::GRAY8 => Pixels::Grey,
                _ => return None,
            };
            Some((pixels, info.size().width as usize, info.size().height as usize))
        }
        _ => None,
    }
}

fn pod(subtype: MediaSubtype) -> Vec<u8> {
    let mut format = object!(
        SpaTypes::ObjectParamFormat,
        ParamType::EnumFormat,
        property!(FormatProperties::MediaType, Id, MediaType::Video),
        property!(FormatProperties::MediaSubtype, Id, subtype),
        property!(
            FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            Rectangle { width: WIDTH, height: HEIGHT },
            Rectangle { width: 160, height: 120 },
            Rectangle { width: 4096, height: 4096 }
        ),
        property!(
            FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            Fraction { num: 30, denom: 1 },
            Fraction { num: 0, denom: 1 },
            Fraction { num: 120, denom: 1 }
        ),
    );
    if subtype == MediaSubtype::Raw {
        format.properties.push(property!(
            FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::YUY2,
            VideoFormat::YUY2,
            VideoFormat::NV12,
            VideoFormat::I420,
            VideoFormat::RGB,
            VideoFormat::BGR,
            VideoFormat::RGBx,
            VideoFormat::BGRx,
            VideoFormat::RGBA,
            VideoFormat::BGRA,
            VideoFormat::GRAY8
        ));
    }
    PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(format)).map(|(written, _)| written.into_inner()).unwrap_or_default()
}

fn devices() -> Vec<Source> {
    let mut nodes = v4l::context::enum_devices();
    nodes.sort_by_key(v4l::context::Node::index);
    nodes
        .iter()
        .filter_map(|node| {
            let capabilities = Device::with_path(node.path()).ok()?.query_caps().ok()?;
            let captures = capabilities.capabilities.contains(Flags::VIDEO_CAPTURE) && capabilities.capabilities.contains(Flags::STREAMING);
            captures.then(|| Source { id: node.path().to_string_lossy().into_owned(), name: capabilities.card.trim_end_matches('\0').to_owned() })
        })
        .collect()
}

fn refused(error: &std::io::Error) -> Trouble {
    match error.raw_os_error() {
        Some(libc_code) if libc_code == EBUSY => Trouble::Busy,
        _ if error.kind() == std::io::ErrorKind::PermissionDenied => Trouble::Refused,
        _ => Trouble::Failed(error.to_string()),
    }
}

const EBUSY: i32 = 16;

fn through_device(chosen: &str, viewer: &dyn Viewer) -> Result<(), Trouble> {
    let sources = devices();
    let Some(source) = sources.iter().find(|source| source.id == chosen).or_else(|| sources.first()).cloned() else {
        let closed = v4l::context::enum_devices().iter().any(|node| Device::with_path(node.path()).is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied));
        return Err(if closed { Trouble::Refused } else { Trouble::Missing });
    };
    viewer.sources(sources, &source.id);
    let device = Device::with_path(&source.id).map_err(|error| refused(&error))?;
    let offered: Vec<FourCC> = device.enum_formats().map(|formats| formats.into_iter().map(|format| format.fourcc).collect()).unwrap_or_default();
    let mut format = device.format().map_err(|error| refused(&error))?;
    if let Some(wanted) = [b"MJPG", b"YUYV", b"NV12", b"YU12"].into_iter().map(FourCC::new).find(|fourcc| offered.contains(fourcc)) {
        format.fourcc = wanted;
        (format.width, format.height) = (WIDTH, HEIGHT);
        format = device.set_format(&format).map_err(|error| refused(&error))?;
    }
    let pixels = match &format.fourcc.repr {
        b"MJPG" | b"JPEG" => Pixels::Jpeg,
        b"YUYV" => Pixels::Yuyv,
        b"NV12" => Pixels::Nv12,
        b"YU12" => Pixels::I420,
        b"RGB3" => Pixels::Rgb,
        b"BGR3" => Pixels::Bgr,
        b"GREY" => Pixels::Grey,
        _ => return Err(Trouble::Failed(format!("the picture format {} is not known", format.fourcc))),
    };
    let mut stream = MmapStream::with_buffers(&device, Type::VideoCapture, 4).map_err(|error| refused(&error))?;
    stream.set_timeout(Duration::from_secs(1));
    let mut last = Instant::now();
    while !viewer.stopped() {
        match stream.next() {
            Ok((data, meta)) => {
                let used = &data[..(meta.bytesused as usize).min(data.len())];
                if let Some(taken) = picture(pixels, format.width as usize, format.height as usize, &[(used, format.stride as usize)]) {
                    last = Instant::now();
                    viewer.show(taken);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => {}
            Err(error) => return Err(refused(&error)),
        }
        if last.elapsed() > FIRST_PICTURE {
            return Err(Trouble::Busy);
        }
    }
    Ok(())
}
