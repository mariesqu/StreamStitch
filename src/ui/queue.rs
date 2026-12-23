//! The rows of the list and what may run when. It starts nothing by itself.

/// How many jobs run at a time.
const AT_ONCE: usize = 2;
/// How many links are looked up at a time, beside the jobs. More would make
/// sites refuse some of them.
const LOOKUPS_AT_ONCE: usize = 4;

/// What a row works on.
pub trait Target {
    /// Both write to the same place.
    fn clashes(&self, other: &Self) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// A link or a folder is being read.
    LookingUp,
    /// It waits for the person.
    ToChoose,
    Waiting,
    Running,
    Done,
    Failed,
    Stopped,
}

pub struct Row<T> {
    pub id: i32,
    /// `None` for files from the disk.
    pub link: Option<String>,
    pub state: State,
    /// A thread works for it.
    pub busy: bool,
    pub item: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    LookUp(i32),
    Job(i32),
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    No,
    /// Asked for while something runs.
    Waiting,
    Running,
}

pub struct Queue<T> {
    /// In the order of the list: the newest on top. The ids are in the order
    /// in which they were added.
    rows: Vec<Row<T>>,
    last_id: i32,
    update: Update,
}

impl<T: Target> Queue<T> {
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            last_id: 0,
            update: Update::No,
        }
    }

    pub fn position(&self, id: i32) -> Option<usize> {
        self.rows.iter().position(|row| row.id == id)
    }

    pub fn items(&self) -> impl Iterator<Item = (i32, &T)> {
        self.rows.iter().map(|row| (row.id, &row.item))
    }

    pub fn get_mut(&mut self, id: i32) -> Option<&mut Row<T>> {
        self.rows.iter_mut().find(|row| row.id == id)
    }

    /// Puts them on top, the first one first. Returns their ids.
    pub fn add(&mut self, state: State, items: Vec<(Option<String>, T)>) -> Vec<i32> {
        let first = self.last_id + 1;
        self.last_id += items.len() as i32;
        let rows = (first..).zip(items).map(|(id, (link, item))| Row {
            id,
            link,
            state,
            busy: false,
            item,
        });
        self.rows.splice(0..0, rows);
        (first..=self.last_id).collect()
    }

    /// Returns where it was. A row with a thread stays, unless that only scans
    /// a folder: a scan cannot be stopped, and its answer can be ignored.
    pub fn remove(&mut self, id: i32) -> Option<usize> {
        let position = self.position(id)?;
        let row = &self.rows[position];
        let scans = row.state == State::LookingUp && row.link.is_none();
        if row.busy && !scans {
            return None;
        }
        self.rows.remove(position);
        Some(position)
    }

    pub fn finish(&mut self, id: i32, state: State) {
        if let Some(row) = self.get_mut(id) {
            row.busy = false;
            row.state = state;
        }
    }

    pub fn update(&self) -> Update {
        self.update
    }

    pub fn ask_for_update(&mut self) {
        if self.update == Update::No {
            self.update = Update::Waiting;
        }
    }

    pub fn finish_update(&mut self) {
        self.update = Update::No;
    }

    /// The next thing to start, which then counts as started. The update runs
    /// alone: it replaces the program that the others use.
    pub fn start_next(&mut self) -> Option<Start> {
        match self.update {
            Update::Running => return None,
            Update::Waiting if self.rows.iter().any(|row| row.busy) => return None,
            Update::Waiting => {
                self.update = Update::Running;
                return Some(Start::Update);
            }
            Update::No => {}
        }

        // A scan of a folder is not counted: it asks no site.
        let looks_up = |row: &&Row<T>| row.state == State::LookingUp && row.link.is_some();
        let busy = self.rows.iter().filter(looks_up).filter(|row| row.busy);
        let is_full = busy.count() >= LOOKUPS_AT_ONCE;
        let to_look_up = |row: &&mut Row<T>| {
            row.state == State::LookingUp && !row.busy && (row.link.is_none() || !is_full)
        };
        if let Some(row) = self.rows.iter_mut().find(to_look_up) {
            row.busy = true;
            return Some(Start::LookUp(row.id));
        }

        let running = |row: &&Row<T>| row.state == State::Running;
        if self.rows.iter().filter(running).count() >= AT_ONCE {
            return None;
        }
        // The one that was added first, not the one on top.
        let can_run = |row: &&Row<T>| {
            let clashes = |other: &Row<T>| {
                (row.link.is_some() && other.link == row.link) || row.item.clashes(&other.item)
            };
            row.state == State::Waiting && !self.rows.iter().filter(running).any(clashes)
        };
        let next = self.rows.iter().filter(can_run).map(|row| row.id).min()?;
        let row = self.get_mut(next)?;
        row.state = State::Running;
        row.busy = true;
        Some(Start::Job(row.id))
    }

    /// Such as "2 running, 1 waiting". `None` when the list is empty.
    pub fn summary(&self) -> Option<String> {
        if self.rows.is_empty() {
            return None;
        }
        let count = |state| self.rows.iter().filter(|row| row.state == state).count();
        // Files from the disk are not a question the app asks.
        let to_choose = |row: &&Row<T>| row.state == State::ToChoose && row.link.is_some();
        // It waits for an update or for the other lookups.
        let idle = |row: &&Row<T>| row.state == State::LookingUp && !row.busy;
        let idle = self.rows.iter().filter(idle).count();
        let failed = count(State::Failed);
        let needs = if failed == 1 { "needs you" } else { "need you" };
        let parts: Vec<_> = [
            (count(State::Running), "running"),
            (count(State::Waiting) + idle, "waiting"),
            (count(State::LookingUp) - idle, "looking up"),
            (self.rows.iter().filter(to_choose).count(), "to choose"),
            (failed, needs),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{count} {what}"))
        .collect();
        Some(if parts.is_empty() {
            "Nothing running".into()
        } else {
            parts.join(", ")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Files with the same number, other than 0, go to the same place.
    impl Target for u8 {
        fn clashes(&self, other: &Self) -> bool {
            *self != 0 && self == other
        }
    }

    /// Rows with these links, added at once.
    fn queue(links: &[&str], state: State) -> Queue<u8> {
        let mut queue = Queue::new();
        add(&mut queue, links, state);
        queue
    }

    fn add(queue: &mut Queue<u8>, links: &[&str], state: State) -> Vec<i32> {
        let link = |link: &&str| (Some((*link).into()), 0);
        queue.add(state, links.iter().map(link).collect())
    }

    /// A row for files from the disk.
    fn add_files(queue: &mut Queue<u8>, state: State) -> i32 {
        queue.add(state, vec![(None, 0)])[0]
    }

    fn start_all(queue: &mut Queue<u8>) -> Vec<Start> {
        std::iter::from_fn(|| queue.start_next()).collect()
    }

    /// The links of the rows in this state.
    fn links(queue: &Queue<u8>, state: State) -> Vec<&str> {
        let rows = queue.rows.iter().filter(|row| row.state == state);
        rows.filter_map(|row| row.link.as_deref()).collect()
    }

    fn id(queue: &Queue<u8>, link: &str) -> i32 {
        let has_link = |row: &&Row<u8>| row.link.as_deref() == Some(link);
        queue.rows.iter().find(has_link).unwrap().id
    }

    #[test]
    fn two_run_at_a_time() {
        let mut queue = queue(&["a", "b", "c", "d"], State::Waiting);
        start_all(&mut queue);
        assert_eq!(links(&queue, State::Running), ["a", "b"]);
        assert_eq!(links(&queue, State::Waiting), ["c", "d"]);

        queue.finish(id(&queue, "b"), State::Done);
        assert_eq!(start_all(&mut queue), [Start::Job(id(&queue, "c"))]);
        assert_eq!(links(&queue, State::Running), ["a", "c"]);
    }

    #[test]
    fn new_rows_are_on_top_and_start_last() {
        let mut queue = queue(&["a", "b", "c"], State::Waiting);
        add(&mut queue, &["d", "e"], State::Waiting);
        assert_eq!(links(&queue, State::Waiting), ["d", "e", "a", "b", "c"]);
        let ids = ["a", "b", "c", "d", "e"].map(|link| id(&queue, link));
        assert_eq!(
            start_all(&mut queue),
            [Start::Job(ids[0]), Start::Job(ids[1])]
        );
        for i in 0..3 {
            queue.finish(ids[i], State::Done);
            assert_eq!(start_all(&mut queue), [Start::Job(ids[i + 2])]);
        }
    }

    #[test]
    fn a_failure_or_a_stop_makes_room_for_the_next() {
        let mut queue = queue(&["a", "b", "c", "d"], State::Waiting);
        start_all(&mut queue);
        queue.finish(id(&queue, "a"), State::Failed);
        queue.finish(id(&queue, "b"), State::Stopped);
        start_all(&mut queue);
        assert_eq!(links(&queue, State::Running), ["c", "d"]);
    }

    #[test]
    fn the_same_link_never_runs_twice_at_once() {
        let mut queue = queue(&["a", "a", "b"], State::Waiting);
        start_all(&mut queue);
        assert_eq!(links(&queue, State::Running), ["a", "b"]);
        queue.finish(id(&queue, "b"), State::Done);
        assert_eq!(start_all(&mut queue), []);
        queue.finish(id(&queue, "a"), State::Done);
        start_all(&mut queue);
        assert_eq!(links(&queue, State::Running), ["a"]);
    }

    #[test]
    fn joins_have_no_link_in_common() {
        let mut queue = Queue::new();
        add_files(&mut queue, State::Waiting);
        add_files(&mut queue, State::Waiting);
        assert_eq!(start_all(&mut queue).len(), 2);
    }

    #[test]
    fn two_that_write_to_the_same_place_never_run_together() {
        let mut queue = Queue::new();
        let add = |place| (None, place);
        let ids = queue.add(State::Waiting, vec![add(1), add(1), add(2)]);
        assert_eq!(
            start_all(&mut queue),
            [Start::Job(ids[0]), Start::Job(ids[2])]
        );
        queue.finish(ids[2], State::Done);
        assert_eq!(start_all(&mut queue), []);
        queue.finish(ids[0], State::Done);
        assert_eq!(start_all(&mut queue), [Start::Job(ids[1])]);
    }

    #[test]
    fn many_lookups_take_turns() {
        let mut queue = queue(&["a", "b", "c", "d", "e", "f"], State::LookingUp);
        let scan = add_files(&mut queue, State::LookingUp);
        // The scan and four links.
        let started = start_all(&mut queue);
        assert_eq!(started.len(), 5);
        assert!(started.contains(&Start::LookUp(scan)));
        queue.finish(id(&queue, "a"), State::ToChoose);
        assert_eq!(start_all(&mut queue), [Start::LookUp(id(&queue, "e"))]);
    }

    #[test]
    fn a_lookup_starts_at_once_and_takes_no_place() {
        let mut queue = queue(&["a", "b", "c"], State::Waiting);
        start_all(&mut queue);
        let ids = add(&mut queue, &["d", "d"], State::LookingUp);
        assert_eq!(
            start_all(&mut queue),
            [Start::LookUp(ids[0]), Start::LookUp(ids[1])]
        );

        queue.finish(id(&queue, "a"), State::Done);
        assert_eq!(start_all(&mut queue), [Start::Job(id(&queue, "c"))]);
    }

    #[test]
    fn an_update_waits_until_nothing_runs_and_runs_alone() {
        let mut queue = queue(&["a", "b", "c"], State::Waiting);
        start_all(&mut queue);
        queue.ask_for_update();
        assert_eq!(start_all(&mut queue), []);
        assert_eq!(queue.update(), Update::Waiting);

        queue.finish(id(&queue, "a"), State::Done);
        add(&mut queue, &["d"], State::LookingUp);
        assert_eq!(start_all(&mut queue), []);

        queue.finish(id(&queue, "b"), State::Failed);
        assert_eq!(start_all(&mut queue), [Start::Update]);
        assert_eq!(queue.update(), Update::Running);
        queue.ask_for_update();
        assert_eq!(queue.update(), Update::Running);

        queue.finish_update();
        assert_eq!(
            start_all(&mut queue),
            [Start::LookUp(id(&queue, "d")), Start::Job(id(&queue, "c"))]
        );
    }

    #[test]
    fn an_update_waits_for_a_lookup_too() {
        let mut queue = queue(&["a"], State::LookingUp);
        start_all(&mut queue);
        queue.ask_for_update();
        assert_eq!(start_all(&mut queue), []);
        queue.finish(id(&queue, "a"), State::ToChoose);
        assert_eq!(start_all(&mut queue), [Start::Update]);
    }

    #[test]
    fn a_row_with_a_thread_cannot_be_removed() {
        let mut queue = queue(&["a", "b", "c"], State::Waiting);
        start_all(&mut queue);
        let (a, c) = (id(&queue, "a"), id(&queue, "c"));
        assert_eq!(queue.remove(a), None);
        assert_eq!(queue.remove(c), Some(2));
        assert_eq!(queue.remove(c), None);
        queue.finish(a, State::Stopped);
        assert_eq!(queue.remove(a), Some(0));

        let scan = add_files(&mut queue, State::LookingUp);
        start_all(&mut queue);
        assert_eq!(queue.remove(scan), Some(0));
    }

    #[test]
    fn the_summary_counts_what_matters() {
        let mut queue = queue(&[], State::Waiting);
        assert_eq!(queue.summary(), None);
        add(&mut queue, &["done"], State::Done);
        add(&mut queue, &["stopped"], State::Stopped);
        // Two files that are still being picked.
        add_files(&mut queue, State::ToChoose);
        assert_eq!(queue.summary().unwrap(), "Nothing running");

        add(&mut queue, &["x"], State::Failed);
        assert_eq!(queue.summary().unwrap(), "1 needs you");
        add_files(&mut queue, State::Failed);
        add(&mut queue, &["y"], State::ToChoose);
        add(&mut queue, &["z"], State::LookingUp);
        add(&mut queue, &["a", "b", "c"], State::Waiting);
        start_all(&mut queue);
        assert_eq!(
            queue.summary().unwrap(),
            "2 running, 1 waiting, 1 looking up, 1 to choose, 2 need you"
        );
        // Held by the update, so it does not look anything up.
        queue.ask_for_update();
        add(&mut queue, &["held"], State::LookingUp);
        start_all(&mut queue);
        assert!(queue.summary().unwrap().contains("2 waiting, 1 looking up"));
    }
}
