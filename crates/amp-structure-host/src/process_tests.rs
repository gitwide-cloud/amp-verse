use super::*;
use tokio::{io::AsyncReadExt, net::TcpListener};
fn command(mode: &str) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args([
        "--exact",
        "process::tests::fixture_process",
        "--ignored",
        "--nocapture",
    ])
    .env("AMP_BEAT_HOST_TEST_MODE", mode);
    c
}
#[test]
#[ignore = "Owned subprocess fixture, invoked only by these tests"]
fn fixture_process() {
    use std::io::Write;
    let mode = std::env::var("AMP_BEAT_HOST_TEST_MODE").unwrap();
    match mode.as_str() {
        "echo" => {
            let mut input = Vec::new();
            std::io::Read::read_to_end(&mut std::io::stdin(), &mut input).unwrap();
            println!("owned echo {}", input.len());
        }
        "fail" => {
            eprintln!("owned explicit failure");
            std::process::exit(7);
        }
        "error-success" => {
            eprintln!("reported decode error");
            println!("partial audio");
        }
        "flood" => {
            let _ = std::io::stdout().write_all(&vec![0xab; 2 * 1024 * 1024]);
        }
        "stem-flood" => {
            let _ = std::io::stdout().write_all(&vec![0xab; crate::stem_window::MAX_OUTPUT + 1]);
        }
        "descendant" => {
            let mut socket =
                std::net::TcpStream::connect(std::env::var("AMP_BEAT_HOST_TEST_READY").unwrap())
                    .unwrap();
            socket.write_all(b"ready").unwrap();
            std::thread::sleep(Duration::from_secs(30));
            drop(socket);
        }
        "parent-success" | "parent-fail" => {
            let ready = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            child
                .args([
                    "--exact",
                    "process::tests::fixture_process",
                    "--ignored",
                    "--nocapture",
                ])
                .env("AMP_BEAT_HOST_TEST_MODE", "notifying-descendant")
                .env(
                    "AMP_BEAT_HOST_PARENT_READY",
                    ready.local_addr().unwrap().to_string(),
                )
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                child.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
            }
            let mut child = child.spawn().unwrap();
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            let (mut socket, _) = ready.accept().unwrap();
            let mut bytes = [0; 5];
            std::io::Read::read_exact(&mut socket, &mut bytes).unwrap();
            assert_eq!(&bytes, b"ready");
            println!("owned parent exit");
            std::process::exit(if mode == "parent-fail" { 7 } else { 0 });
        }
        "notifying-descendant" => {
            let mut socket =
                std::net::TcpStream::connect(std::env::var("AMP_BEAT_HOST_TEST_READY").unwrap())
                    .unwrap();
            socket.write_all(b"ready").unwrap();
            let mut parent =
                std::net::TcpStream::connect(std::env::var("AMP_BEAT_HOST_PARENT_READY").unwrap())
                    .unwrap();
            parent.write_all(b"ready").unwrap();
            std::thread::sleep(Duration::from_secs(30));
            drop(socket);
        }
        "parent" => {
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            child
                .args([
                    "--exact",
                    "process::tests::fixture_process",
                    "--ignored",
                    "--nocapture",
                ])
                .env("AMP_BEAT_HOST_TEST_MODE", "descendant");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                child.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
            }
            let mut child = child.spawn().unwrap();
            std::thread::sleep(Duration::from_secs(30));
            let _ = child.wait();
        }
        "sleep" => std::thread::sleep(Duration::from_secs(30)),
        _ => panic!("Unknown owned fixture mode"),
    }
}
#[tokio::test]
async fn a_successful_exit_cannot_hide_reported_section_decode_errors() {
    let (_control, mut stop) = cancellation();
    let error = run_section_decode(command("error-success"), &mut stop)
        .await
        .unwrap_err();
    assert!(error.contains("reported decode error"), "{error}");
    // Other worker protocols may legitimately log diagnostics on stderr.
    let output = run_section(command("error-success"), b"", &mut stop)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&output).contains("partial audio"));
}
#[tokio::test]
async fn output_and_explicit_failure_are_distinguished() {
    let (_control, mut stop) = cancellation();
    let bytes = run(
        command("echo"),
        b"owned input",
        &mut stop,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    assert!(String::from_utf8(bytes).unwrap().contains("owned echo 11"));
    let error = run(command("fail"), b"", &mut stop, Duration::from_secs(10))
        .await
        .unwrap_err();
    assert!(error.contains("owned explicit failure"));
}
#[tokio::test]
async fn cancellation_kills_descendants_with_unconsumed_input() {
    cancellation_tree(false).await;
}
#[tokio::test]
async fn losing_the_controller_cancels_and_reaps_the_tree() {
    cancellation_tree(true).await;
}
async fn cancellation_tree(drop_owner: bool) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut cmd = command("parent");
    cmd.env(
        "AMP_BEAT_HOST_TEST_READY",
        listener.local_addr().unwrap().to_string(),
    );
    let (control, mut stop) = cancellation();
    let started = std::time::Instant::now();
    let observe = async {
        let (mut socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let mut ready = [0; 5];
        socket.read_exact(&mut ready).await.unwrap();
        assert_eq!(&ready, b"ready");
        if drop_owner {
            drop(control);
        } else {
            control.cancel();
        }
        let mut eof = [0; 1];
        match tokio::time::timeout(Duration::from_secs(2), socket.read(&mut eof))
            .await
            .unwrap()
        {
            Ok(0) => (),
            // Windows aborts a killed process's socket rather than sending FIN.
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => (),
            other => panic!("Descendant must close its held socket: {other:?}"),
        }
    };
    let input = vec![b'x'; 65536];
    let (result, ()) = tokio::join!(
        run(cmd, &input, &mut stop, Duration::from_secs(10)),
        observe
    );
    assert!(result.unwrap_err().contains("cancelled"));
    assert!(started.elapsed() < Duration::from_secs(8));
}
#[tokio::test]
async fn deadline_and_stream_bounds_terminate_the_child() {
    let (_control, mut stop) = cancellation();
    let started = std::time::Instant::now();
    assert!(
        run(command("sleep"), b"", &mut stop, Duration::from_millis(100))
            .await
            .unwrap_err()
            .contains("deadline")
    );
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(
        run(command("flood"), b"", &mut stop, Duration::from_secs(10))
            .await
            .unwrap_err()
            .contains("stream exceeds")
    );
}
#[tokio::test]
async fn cancelled_or_invalid_jobs_never_launch_an_executable() {
    let (control, mut stop) = cancellation();
    control.cancel();
    assert!(
        run(
            Command::new("never-launch-this-worker"),
            b"",
            &mut stop,
            Duration::from_secs(1)
        )
        .await
        .unwrap_err()
        .contains("before launch")
    );
    let (_control, mut stop) = cancellation();
    assert!(
        run(
            Command::new("never-launch-this-worker"),
            &vec![0; 65537],
            &mut stop,
            Duration::from_secs(1)
        )
        .await
        .unwrap_err()
        .contains("bounds")
    );
}

#[tokio::test]
async fn parent_exit_cannot_leave_a_detached_stdio_descendant() {
    for mode in ["parent-success", "parent-fail"] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut cmd = command(mode);
        cmd.env(
            "AMP_BEAT_HOST_TEST_READY",
            listener.local_addr().unwrap().to_string(),
        );
        let (_control, mut stop) = cancellation();
        let observe = async {
            let (mut socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut ready = [0; 5];
            socket.read_exact(&mut ready).await.unwrap();
            assert_eq!(&ready, b"ready");
            let mut eof = [0; 1];
            match tokio::time::timeout(Duration::from_secs(2), socket.read(&mut eof))
                .await
                .unwrap()
            {
                Ok(0) => (),
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => (),
                other => panic!("Exited parent left a live descendant: {other:?}"),
            }
        };
        let (result, ()) = tokio::join!(run(cmd, b"", &mut stop, Duration::from_secs(10)), observe);
        if mode == "parent-success" {
            assert!(
                String::from_utf8(result.unwrap())
                    .unwrap()
                    .contains("owned parent exit")
            );
        } else {
            assert!(result.unwrap_err().contains("Worker failed"));
        }
    }
}

#[tokio::test]
async fn explicit_pcm_output_limit_does_not_relax_worker_json_limit() {
    let (_control, mut stop) = cancellation();
    let bytes = run_bounded(
        command("flood"),
        b"",
        &mut stop,
        Duration::from_secs(10),
        3 * 1024 * 1024,
    )
    .await
    .unwrap();
    assert_eq!(
        bytes.iter().filter(|&&byte| byte == 0xab).count(),
        2 * 1024 * 1024
    );
    for limit in [0, 30_000 * 441 * 4 + 1] {
        assert!(
            run_bounded(
                Command::new("must-not-launch"),
                b"",
                &mut stop,
                Duration::from_secs(1),
                limit
            )
            .await
            .unwrap_err()
            .contains("bounds")
        );
    }
    assert!(
        run(command("flood"), b"", &mut stop, Duration::from_secs(10))
            .await
            .unwrap_err()
            .contains("stream exceeds")
    );
}

#[tokio::test]
async fn stem_transport_accepts_binary_input_without_relaxing_existing_json_bounds() {
    let (_control, mut stop) = cancellation();
    let input = vec![0x12; 70000];
    let result = run_stem_chunk(command("echo"), &input, &mut stop)
        .await
        .unwrap();
    assert!(
        String::from_utf8(result)
            .unwrap()
            .contains("owned echo 70000")
    );
    assert!(
        run(
            Command::new("must-not-launch"),
            &input,
            &mut stop,
            Duration::from_secs(1)
        )
        .await
        .unwrap_err()
        .contains("bounds")
    );
    assert!(
        run_stem_chunk(
            Command::new("must-not-launch"),
            &vec![0; crate::stem_window::MAX_INPUT + 1],
            &mut stop
        )
        .await
        .unwrap_err()
        .contains("bounds")
    );
    assert!(
        run_section(Command::new("must-not-launch"), &vec![0; 16385], &mut stop)
            .await
            .unwrap_err()
            .contains("bounds")
    );
}

#[tokio::test]
async fn binary_stem_output_stays_bounded_and_cancellation_is_pushed() {
    let (control, mut stop) = cancellation();
    assert!(
        run_stem_chunk(command("stem-flood"), b"", &mut stop)
            .await
            .unwrap_err()
            .contains("stream exceeds")
    );
    control.cancel();
    assert!(
        run_stem_chunk(Command::new("must-not-launch"), b"", &mut stop)
            .await
            .unwrap_err()
            .contains("cancelled")
    );
    assert!(
        run_section(Command::new("must-not-launch"), b"", &mut stop)
            .await
            .unwrap_err()
            .contains("cancelled")
    );
}
