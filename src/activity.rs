//! Everything that wants the resting notch, and which one gets it.

/// Earlier wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Alert,
    Timer,
    Notice,
    Media,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub id: &'static str,
    pub icon: &'static str,
    pub text: String,
    /// Shown after the text, less important.
    pub detail: String,
    /// Shown as a bar, from 0 to 1.
    pub level: Option<f32>,
    pub priority: Priority,
    pub expires: Option<u64>,
}

#[derive(Default)]
pub struct Activities(Vec<Activity>);

impl Activities {
    /// Adds the activity, or replaces the one with the same id.
    pub fn show(&mut self, activity: Activity) {
        self.clear(activity.id);
        self.0.push(activity);
    }

    pub fn clear(&mut self, id: &str) {
        self.0.retain(|a| a.id != id);
    }

    /// The most important activity, newest first among equals.
    pub fn current(&mut self, now: u64) -> Option<&Activity> {
        self.0.retain(|a| a.expires.is_none_or(|at| at > now));
        self.0.iter().rev().min_by_key(|a| a.priority)
    }

    pub fn next_wake(&self) -> Option<u64> {
        self.0.iter().filter_map(|a| a.expires).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(id: &'static str, priority: Priority, expires: Option<u64>) -> Activity {
        Activity { id, icon: "", text: id.into(), detail: String::new(), level: None, priority, expires }
    }

    #[test]
    fn notice_covers_media_until_it_expires() {
        let mut list = Activities::default();
        list.show(activity("copied", Priority::Notice, Some(1000)));
        list.show(activity("media", Priority::Media, None));
        assert_eq!(list.next_wake(), Some(1000));
        assert_eq!(list.current(999).unwrap().id, "copied");
        assert_eq!(list.current(1000).unwrap().id, "media");
        assert_eq!(list.next_wake(), None);
    }

    #[test]
    fn newest_wins_among_equals_and_clear_removes() {
        let mut list = Activities::default();
        list.show(activity("a", Priority::Notice, None));
        list.show(activity("b", Priority::Notice, None));
        assert_eq!(list.current(0).unwrap().id, "b");
        list.clear("b");
        list.clear("a");
        assert!(list.current(0).is_none());
    }
}
