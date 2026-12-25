#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{Listener, Stream, User, peer};
#[cfg(windows)]
pub use windows::{Listener, Stream, User, desktop_address, peer};

#[cfg(target_os = "linux")]
pub use unix::{default_socket, default_state};
#[cfg(windows)]
pub use windows::{default_socket, default_state};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Owner,
    AnyUser,
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
    use std::net::Shutdown;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use super::*;

    fn address() -> (tempfile::TempDir, PathBuf) {
        let directory = tempfile::TempDir::new().unwrap();
        let address = directory.path().join("test.sock");
        (directory, address)
    }

    #[test]
    fn both_ends_talk_and_several_clients_are_served() {
        let (_directory, address) = address();
        let listener = Listener::bind(&address, Reach::Owner).unwrap();
        let server = std::thread::spawn(move || {
            for _ in 0..3 {
                let mut stream = listener.accept().unwrap();
                assert_eq!(peer(&stream).unwrap(), User::current().unwrap());
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
                stream.write_all(line.to_uppercase().as_bytes()).unwrap();
            }
        });
        for word in ["one\n", "two\n", "three\n"] {
            let stream = Stream::connect(&address).unwrap();
            assert_eq!(peer(&stream).unwrap(), User::current().unwrap());
            (&stream).write_all(word.as_bytes()).unwrap();
            let mut answer = String::new();
            (&stream).read_to_string(&mut answer).unwrap();
            assert_eq!(answer, word.to_uppercase());
        }
        server.join().unwrap();
    }

    #[test]
    fn a_large_message_passes_while_the_other_side_reads_slowly() {
        let (_directory, address) = address();
        let listener = Listener::bind(&address, Reach::Owner).unwrap();
        let sent = vec![7u8; 3 * 1024 * 1024];
        let expected = sent.len();
        let client = std::thread::spawn(move || Stream::connect(&address).unwrap().write_all(&sent).unwrap());
        let mut stream = listener.accept().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let mut received = Vec::new();
        stream.read_to_end(&mut received).unwrap();
        client.join().unwrap();
        assert_eq!(received.len(), expected);
    }

    #[test]
    fn a_silent_client_runs_into_the_read_timeout() {
        let (_directory, address) = address();
        let listener = Listener::bind(&address, Reach::Owner).unwrap();
        let client = Stream::connect(&address).unwrap();
        let mut stream = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let error = stream.read(&mut [0; 8]).unwrap_err();
        assert!(matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut), "{error}");
        drop(client);
        assert_eq!(stream.read(&mut [0; 8]).unwrap(), 0);
    }

    #[test]
    fn a_shutdown_ends_a_read_that_waits_in_another_thread() {
        let (_directory, address) = address();
        let listener = Listener::bind(&address, Reach::Owner).unwrap();
        let stream = Stream::connect(&address).unwrap();
        let _other = listener.accept().unwrap();
        let mut waiting = stream.try_clone().unwrap();
        let started = Instant::now();
        let reader = std::thread::spawn(move || waiting.read(&mut [0; 8]));
        std::thread::sleep(Duration::from_millis(50));
        stream.shutdown(Shutdown::Both).unwrap();
        assert_eq!(reader.join().unwrap().unwrap(), 0);
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!((&stream).write_all(b"late").is_err());
    }

    #[test]
    fn nobody_answers_where_nothing_listens() {
        let (_directory, address) = address();
        assert!(Stream::connect(&address).is_err());
    }

    #[test]
    fn an_address_in_use_is_left_alone_and_a_stale_one_is_taken_over() {
        let (_directory, address) = address();
        let first = Listener::bind(&address, Reach::Owner).unwrap();
        assert!(Listener::bind(&address, Reach::Owner).is_err());
        drop(first);
        let listener = Listener::bind(&address, Reach::Owner).unwrap();
        let _client = Stream::connect(&address).unwrap();
        listener.accept().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_reach_decides_who_may_open_the_socket() {
        use std::os::unix::fs::PermissionsExt;
        for (reach, mode) in [(Reach::Owner, 0o600), (Reach::AnyUser, 0o666)] {
            let (_directory, address) = address();
            let _listener = Listener::bind(&address, reach).unwrap();
            assert_eq!(std::fs::metadata(&address).unwrap().permissions().mode() & 0o777, mode);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_user_is_found_by_id_and_unknown_names_are_refused() {
        assert_eq!(User::named(&unsafe { libc::getuid() }.to_string()).unwrap(), User::current().unwrap());
        assert_eq!(User::named("root").unwrap(), User::named("0").unwrap());
        assert!(User::named("no-such-tessera-user").is_err());
    }
}
