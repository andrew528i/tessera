use cxx_qt_lib::QString;

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        type Probe = super::ProbeRust;

        #[qinvokable]
        fn answer(&self, question: &QString) -> QString;
    }
}

#[derive(Default)]
pub struct ProbeRust;

impl ffi::Probe {
    fn answer(&self, question: &QString) -> QString {
        println!("probe: {question}");
        QString::from("yes")
    }
}
