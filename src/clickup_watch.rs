use super::*;
use crate::pull_requests::Publication;

const INTERVAL: Duration = Duration::from_secs(15);

pub struct Watch {
    requests: mpsc::Sender<Data>,
    results: mpsc::Receiver<(Data, anyhow::Result<Data>)>,
    snapshot: Option<Data>,
    pending: bool,
    next: Instant,
    trace: bool,
    pub needs_import: bool,
}

impl Watch {
    pub fn start() -> Self {
        let trace = std::env::args().any(|arg| arg == "--watch-timing");
        let (requests, work) = mpsc::channel::<Data>();
        let (out, results) = mpsc::channel();
        std::thread::spawn(move || {
            for previous in work {
                let result = api::Api::new().and_then(|api| api.watch_tasks(&previous));
                if out.send((previous, result)).is_err() {
                    break;
                }
            }
        });
        Self {
            requests,
            results,
            snapshot: None,
            pending: false,
            next: Instant::now(),
            trace,
            needs_import: false,
        }
    }

    pub fn tick(&mut self, data: &Data, pet: &mut pet::Pet) {
        if self
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.team != data.team || snapshot.me != data.me)
        {
            self.snapshot = None;
            self.needs_import = false;
            pet.clear_alerts();
            self.next = Instant::now();
        }
        if let Ok((previous, result)) = self.results.try_recv() {
            self.pending = false;
            if previous.team == data.team && previous.me == data.me {
                match result {
                    Ok(snapshot) => {
                        let changes = pet.sync(&previous, &snapshot);
                        self.needs_import |= changes > 0 || snapshot.jobs.iter().any(|observed| {
                            data.jobs.iter().any(|job| job.id == observed.id
                                && job.phase == Tester && observed.phase == Tester
                                && (job.publication == Publication::AwaitingClose && observed.publication == Publication::Pending
                                    || observed.clickup_listed == Some(true) && job.desc != observed.desc))
                        });
                        if self.trace {
                            let received = now();
                            eprintln!("watch received_ms={received} changes={changes}");
                            for alert in pet.alerts.iter().take(changes) {
                                if let pet::Change::Status(status) = &alert.change {
                                    if let Some(job) =
                                        snapshot.jobs.iter().find(|job| job.id == alert.id)
                                    {
                                        eprintln!(
                                            "status task={} from_clickup_ms={} observed_ms={received} pet={} value={status:?}",
                                            job.id, job.updated, pet.floating.is_some()
                                        );
                                    }
                                }
                            }
                        }
                        pet.announce(changes);
                        self.snapshot = Some(snapshot);
                    }
                    Err(error) => {
                        let delay = match error
                            .downcast_ref::<reqwest::Error>()
                            .and_then(|e| e.status())
                            .map(|s| s.as_u16())
                        {
                            Some(401 | 403) => Duration::from_secs(120),
                            Some(429) => Duration::from_secs(60),
                            _ => Duration::from_secs(30),
                        };
                        self.next = Instant::now() + delay;
                        if self.trace {
                            eprintln!("watch retry_in_s={}", delay.as_secs());
                        }
                    }
                }
            } else {
                self.next = Instant::now();
            }
        }
        if self.pending || Instant::now() < self.next || data.team.is_empty() || data.me.is_empty()
        {
            return;
        }
        let mut baseline = self.snapshot.get_or_insert_with(|| snapshot_from(data)).clone();
        for observed in &mut baseline.jobs {
            if let Some(job) = data.jobs.iter().find(|job| job.id == observed.id) {
                observed.phase = job.phase;
                observed.publication = if job.publication == Publication::AwaitingClose {
                    Publication::AwaitingClose
                } else {
                    Publication::None
                };
            }
        }
        self.pending = self.requests.send(baseline).is_ok();
        self.next = Instant::now() + INTERVAL;
        if self.trace && self.pending {
            eprintln!("watch request_ms={}", now());
        }
    }
}

fn snapshot_from(data: &Data) -> Data {
    Data {
        team: data.team.clone(),
        me: data.me.clone(),
        synced: data.synced,
        jobs: data
            .jobs
            .iter()
            .map(|job| Job {
                id: job.id.clone(),
                title: job.title.clone(),
                name: job.name.clone(),
                group_name: job.group_name.clone(),
                list: job.list.clone(),
                keys: job.keys.clone(),
                remote: job.remote.clone(),
                updated: job.updated.clone(),
                desc: job.desc.clone(),
                phase: job.phase,
                publication: if job.publication == Publication::AwaitingClose {
                    Publication::AwaitingClose
                } else {
                    Publication::None
                },
                deadline: job.deadline,
                inactive: job.inactive,
                clickup_listed: Some(job.listed_on_clickup()),
                ..Job::default()
            })
            .collect(),
        ..Data::default()
    }
}

#[test]
fn delivers_alert_while_worker_is_busy_and_defers_import() {
    let (requests, _) = mpsc::channel();
    let (results, incoming) = mpsc::channel();
    let (actions, work) = mpsc::channel();
    let mut app = empty(actions, mpsc::channel().1);
    app.data = Data {
        team: "workspace".into(),
        me: "03".into(),
        synced: 1,
        ..Data::default()
    };
    app.last = Instant::now() - Duration::from_secs(10);
    let previous = snapshot_from(&app.data);
    let mut latest = previous.clone();
    latest.synced = 2;
    latest.jobs.push(Job {
        id: "fresh".into(),
        title: "Task mới từ ClickUp".into(),
        remote: "Testing".into(),
        ..Job::default()
    });
    app.watch = Some(Watch {
        requests,
        results: incoming,
        snapshot: Some(previous.clone()),
        pending: true,
        next: Instant::now() + INTERVAL,
        trace: false,
        needs_import: false,
    });
    results.send((previous, Ok(latest))).unwrap();
    update(&mut app, Msg::Tick);
    assert_eq!(app.pet.alerts[0].title, "Task mới từ ClickUp");
    assert!(app.data.jobs.is_empty());
    assert!(work.try_recv().is_err());
    app.busy = false;
    update(&mut app, Msg::Tick);
    assert!(matches!(work.try_recv(), Ok(Action::Sync(_))));
    assert!(!app.watch.unwrap().needs_import);
}
