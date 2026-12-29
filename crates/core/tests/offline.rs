//! Prueba integral sin red. El mismo ejecutable actúa como herramienta externa en
//! procesos hijos para probar las tuberías, la cola y la cancelación en Windows.
use linkpull_core::{
    config::Config,
    model::Options,
    queue::{Phase, Queue},
    tools::{self, Task, Tools},
    ytdlp,
};
use std::{
    env, fs,
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(8);
const URL: &str = "https://example.invalid/video?a=1&b=2";

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-version") => println!("ffmpeg version 8.0\n{}", "x".repeat(12_000)),
        Some("--ignore-config") => fixture(&args),
        Some("--fixture-child") => {
            eprintln!("LP_PROGRESS|none|23.5|1048576|12|NA|10485760");
            thread::sleep(Duration::from_secs(20));
        }
        _ => exercise_queue(),
    }
}

fn fixture(args: &[String]) {
    let has = |s: &str| args.iter().any(|arg| arg == s);
    if has("--version") {
        println!("2026.01.01");
        return;
    }
    assert_eq!(args[args.len() - 2], "--");
    let link = args.last().unwrap();
    if has("-J") {
        assert_eq!(link, URL);
        println!(r#"{{"title":"Vídeo local","formats":[{{"height":720.0}}]}}"#);
    } else if link.ends_with("slow") {
        let status = tools::hidden(&env::current_exe().unwrap())
            .arg("--fixture-child")
            .status()
            .unwrap();
        assert!(status.success());
    } else if link.ends_with("error") {
        eprintln!("ERROR: fallo simulado");
        std::process::exit(1);
    } else {
        let dir = &args[args.iter().position(|a| a == "-P").unwrap() + 1];
        let file = Path::new(dir).join("vídeo & sonido.mp4");
        if file.exists() {
            assert!(has("--no-quiet"));
            eprintln!(
                "[download] {} has already been downloaded and merged",
                file.display()
            );
            eprintln!("LP_POST|VideoRemuxer|started");
        } else {
            fs::File::create(&file).unwrap().set_len(2_621_440).unwrap();
            eprintln!("LP_PROGRESS|avc1|100|NA|0|10485760|NA");
            eprintln!("LP_PROGRESS|none|100|NA|0|3670016|NA");
            eprintln!("LP_POST|Merger|started");
        }
        println!("LP_FILE|{}", serde_json::to_string(&file).unwrap());
    }
}

fn exercise_queue() {
    let exe = env::current_exe().unwrap();
    let config = Config {
        ytdlp_path: Some(exe.clone()),
        ffmpeg_path: Some(exe.clone()),
        ..Config::default()
    };
    let (send, recv) = mpsc::channel();
    let task = Task::start(move |job| {
        let tools = tools::detect(job, &config);
        assert_eq!(tools.ytdlp.as_ref().unwrap().path, exe);
        assert_eq!(tools.ffmpeg.as_ref().unwrap().path, exe);
        let preview = ytdlp::analyze(job, &tools, URL).unwrap();
        assert_eq!(preview.title, "Vídeo local");
        assert_eq!(preview.heights, [720]);
        send.send(tools).unwrap();
    })
    .unwrap();
    let tools: Tools = recv.recv_timeout(TIMEOUT).unwrap();
    drop(task);

    let temp = tempfile::tempdir().unwrap();
    let (wake, events) = mpsc::channel();
    let mut queue = Queue::new(move || {
        let _ = wake.send(());
    });
    let dir = temp.path().join("salida de prueba");
    for name in ["slow", "ok", "error"] {
        let link = format!("https://example.invalid/{name}");
        queue.add(link.clone(), link, dir.clone(), Options::default());
    }
    let wait_for = |queue: &mut Queue, index: usize, phase: Phase, limit| {
        let start = Instant::now();
        loop {
            queue.poll(&tools, limit);
            if queue.items[index].phase == phase {
                break;
            }
            events
                .recv_timeout(TIMEOUT.saturating_sub(start.elapsed()))
                .unwrap();
        }
    };
    wait_for(&mut queue, 0, Phase::Audio, 1);
    assert_eq!(queue.items[0].progress.percent, Some(23.5));
    assert_eq!(queue.items[1].phase, Phase::Queued);
    wait_for(&mut queue, 1, Phase::Complete, 2);
    assert_eq!(queue.items[1].status_label(), "Completado");
    assert_eq!(queue.items[1].card_title(), "vídeo & sonido.mp4");
    assert_eq!(queue.items[1].progress.size_mib, Some(2.5));
    assert_eq!(
        queue.items[1].file.as_deref(),
        Some(dir.join("vídeo & sonido.mp4").as_path())
    );
    assert_eq!(queue.items[0].phase, Phase::Audio);
    queue.items[0].cancel();
    wait_for(&mut queue, 0, Phase::Cancelled, 1);
    wait_for(&mut queue, 2, Phase::Error, 1);
    assert_eq!(
        queue.items[2].error.as_deref(),
        Some("ERROR: fallo simulado")
    );
    queue.items[2].link = URL.into();
    queue.items[2].retry();
    wait_for(&mut queue, 2, Phase::Complete, 1);
    let existing = &queue.items[2];
    assert_eq!(existing.status_label(), "Completado · Ya existía en disco");
    assert_eq!(existing.file, queue.items[1].file);
    assert_eq!(existing.count, 1);
    assert_eq!(existing.progress.size_mib, Some(2.5));
    println!(
        "OK · Detección, análisis, progreso, límites 1/2, cancelación del árbol, error y reintento con archivo existente"
    );
}
