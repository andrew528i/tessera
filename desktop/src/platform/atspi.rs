use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use futures_lite::future;
use zbus::{Connection, OwnedObjectPath, OwnedVariant};

const CALL_TIMEOUT: Duration = Duration::from_millis(500);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const MOST_APPLICATIONS: usize = 256;
const MOST_FRAMES: usize = 64;
const PREFIX: &str = "atspi:";

static CONNECTION: Mutex<Option<Connection>> = Mutex::new(None);

async fn within<T>(future: impl Future<Output = Option<T>>) -> Option<T> {
    limited(CALL_TIMEOUT, future).await
}

async fn limited<T>(timeout: Duration, future: impl Future<Output = Option<T>>) -> Option<T> {
    future::or(future, async {
        async_io::Timer::after(timeout).await;
        None
    })
    .await
}

async fn connect() -> Option<Connection> {
    let session = limited(CONNECT_TIMEOUT, async { Connection::session().await.ok() }).await?;
    let reply = within(async { session.call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.a11y.Bus"), "GetAddress", &()).await.ok() }).await?;
    let address: String = reply.body().deserialize().ok()?;
    limited(CONNECT_TIMEOUT, async { zbus::connection::Builder::address(address.as_str()).build().await.ok() }).await
}

fn connection() -> Option<Connection> {
    let mut cached = CONNECTION.lock().unwrap_or_else(PoisonError::into_inner);
    if cached.is_none() {
        *cached = future::block_on(connect());
    }
    cached.clone()
}

fn forget_connection() {
    *CONNECTION.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

async fn children(connection: &Connection, destination: &str, path: &str) -> Option<Vec<(String, OwnedObjectPath)>> {
    let reply = within(async { connection.call_method(Some(destination), path, Some("org.a11y.atspi.Accessible"), "GetChildren", &()).await.ok() }).await?;
    reply.body().deserialize().ok()
}

async fn name(connection: &Connection, destination: &str, path: &str) -> Option<String> {
    let reply = within(async {
        connection
            .call_method(Some(destination), path, Some("org.freedesktop.DBus.Properties"), "Get", &("org.a11y.atspi.Accessible", "Name"))
            .await
            .ok()
    })
    .await?;
    let value: OwnedVariant = reply.body().deserialize().ok()?;
    String::try_from(value).ok()
}

async fn active(connection: &Connection, destination: &str, path: &str) -> Option<bool> {
    let reply = within(async { connection.call_method(Some(destination), path, Some("org.a11y.atspi.Accessible"), "GetState", &()).await.ok() }).await?;
    let states: Vec<u32> = reply.body().deserialize().ok()?;
    Some(states.first().is_some_and(|bits| bits & 0b10 != 0))
}

async fn own(connection: &Connection, destination: &str) -> bool {
    let reply = within(async {
        connection
            .call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "GetConnectionUnixProcessID", &(destination,))
            .await
            .ok()
    })
    .await;
    reply.and_then(|reply| reply.body().deserialize::<u32>().ok()).is_some_and(|pid| pid == std::process::id())
}

fn split(window: &str) -> Option<(&str, &str)> {
    let rest = window.strip_prefix(PREFIX)?;
    let slash = rest.find('/')?;
    Some((&rest[..slash], &rest[slash..]))
}

pub fn available() -> bool {
    let Some(connection) = connection() else {
        eprintln!("GNOME window tracking cannot reach the accessibility bus");
        return false;
    };
    let read = future::block_on(children(&connection, "org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root")).is_some();
    if !read {
        eprintln!("GNOME window tracking cannot read the accessibility tree");
        forget_connection();
    }
    read
}

pub fn active_target() -> Option<Option<(String, String, String)>> {
    let Some(connection) = connection() else {
        eprintln!("GNOME window tracking cannot reach the accessibility bus");
        return None;
    };
    let found = future::block_on(async {
        let asked = limited(CALL_TIMEOUT, async {
            Some(connection.call_method(Some("org.a11y.atspi.Registry"), "/org/a11y/atspi/accessible/root", Some("org.a11y.atspi.Accessible"), "GetChildren", &()).await)
        })
        .await;
        let applications: Vec<(String, OwnedObjectPath)> = match asked.map(|reply| reply.and_then(|reply| reply.body().deserialize())) {
            Some(Ok(applications)) => applications,
            Some(Err(error)) => {
                eprintln!("GNOME window tracking cannot read the accessibility tree: {error}");
                forget_connection();
                return None;
            }
            None => {
                eprintln!("GNOME window tracking got no answer from the accessibility registry within {CALL_TIMEOUT:?}");
                forget_connection();
                return None;
            }
        };
        for (destination, path) in applications.into_iter().take(MOST_APPLICATIONS) {
            let Some(frames) = children(&connection, &destination, path.as_str()).await else {
                continue;
            };
            for (frame_destination, frame_path) in frames.into_iter().take(MOST_FRAMES) {
                if active(&connection, &frame_destination, frame_path.as_str()).await != Some(true) {
                    continue;
                }
                if own(&connection, &frame_destination).await {
                    return Some(Some(None));
                }
                let application = name(&connection, &destination, path.as_str()).await.unwrap_or_default();
                let caption = name(&connection, &frame_destination, frame_path.as_str()).await.unwrap_or_default();
                return Some(Some(Some((format!("{PREFIX}{frame_destination}{}", frame_path.as_str()), caption, application))));
            }
        }
        eprintln!("No window on the accessibility bus is active");
        None
    });
    found.flatten()
}

pub fn is_active(window: &str) -> bool {
    let cached = CONNECTION.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let (Some((destination, path)), Some(connection)) = (split(window), cached) else {
        return false;
    };
    future::block_on(active(&connection, destination, path)) == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_id_names_its_application_and_frame() {
        assert_eq!(split("atspi::1.42/org/a11y/atspi/accessible/7"), Some((":1.42", "/org/a11y/atspi/accessible/7")));
        assert_eq!(split("x11:42"), None);
        assert_eq!(split("atspi::1.42"), None);
    }
}
