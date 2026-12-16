//! Пул фоновых потоков с очередью, которую можно перезаписать
//! (при навигации старые запросы теряют смысл).

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Condvar, Mutex};

use eframe::egui;

struct State {
    queue: VecDeque<PathBuf>,
    active: HashSet<PathBuf>,
    param: u32,
}

pub struct Pool<R> {
    shared: Arc<(Mutex<State>, Condvar)>,
    pub rx: mpsc::Receiver<(PathBuf, R)>,
}

impl<R: Send + 'static> Pool<R> {
    /// `job(path, param)` выполняется в фоне; паника в нём не роняет поток.
    pub fn new(ctx: &egui::Context, name: &str, workers: usize, job: fn(&Path, u32) -> R) -> Self {
        let shared = Arc::new((
            Mutex::new(State { queue: VecDeque::new(), active: HashSet::new(), param: 0 }),
            Condvar::new(),
        ));
        let (tx, rx) = mpsc::channel();
        for n in 0..workers.max(1) {
            let shared = shared.clone();
            let tx = tx.clone();
            let ctx = ctx.clone();
            std::thread::Builder::new()
                .name(format!("{name}-{n}"))
                .spawn(move || loop {
                    let (path, param) = {
                        let (lock, cv) = &*shared;
                        let mut st = lock.lock().unwrap();
                        loop {
                            if let Some(p) = st.queue.pop_front() {
                                st.active.insert(p.clone());
                                break (p, st.param);
                            }
                            st = cv.wait(st).unwrap();
                        }
                    };
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&path, param)));
                    shared.0.lock().unwrap().active.remove(&path);
                    if let Ok(r) = result {
                        if tx.send((path, r)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                })
                .expect("не удалось запустить фоновый поток");
        }
        Self { shared, rx }
    }

    /// Заменяет очередь ожидания новым списком (в порядке приоритета).
    pub fn request(&self, paths: Vec<PathBuf>, param: u32) {
        let (lock, cv) = &*self.shared;
        let mut st = lock.lock().unwrap();
        st.param = param;
        st.queue.clear();
        for p in paths {
            if !st.active.contains(&p) && !st.queue.contains(&p) {
                st.queue.push_back(p);
            }
        }
        cv.notify_all();
    }
}
