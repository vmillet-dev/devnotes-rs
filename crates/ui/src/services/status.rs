//! What was done. Every operation on a library reports, even when nothing changed.

use i18n::Message;

use super::notices::Notices;

#[derive(Debug, Default)]
pub struct StatusNotifier {
    notices: Notices,
}

impl StatusNotifier {
    pub fn report(&mut self, message: Message) {
        self.notices.push(message);
    }

    /// The last report and its number.
    pub fn latest(&self) -> Option<(u64, &Message)> {
        self.shown().next()
    }

    /// Those still shown, the latest first.
    pub fn shown(&self) -> impl Iterator<Item = (u64, &Message)> {
        self.notices.shown()
    }

    pub fn dismiss(&mut self, number: u64) {
        self.notices.dismiss(number);
    }
}

#[cfg(test)]
mod tests {
    use i18n::keys;

    use super::*;

    #[test]
    fn every_report_counts_even_the_same_words() {
        let mut status = StatusNotifier::default();
        let saved = Message::new(keys::errors::RETRY);

        status.report(saved.clone());
        let first = status.latest().unwrap().0;
        status.report(saved);

        assert_ne!(status.latest().unwrap().0, first);
        assert_eq!(status.shown().count(), 2);
    }

    #[test]
    fn the_last_report_is_the_one_not_dismissed() {
        let mut status = StatusNotifier::default();
        status.report(Message::new(keys::errors::RETRY));
        status.report(Message::new(keys::errors::DISMISS));
        let (last, _) = status.latest().unwrap();

        status.dismiss(last);
        assert_eq!(status.latest().unwrap().1.key, keys::errors::RETRY);
        status.dismiss(status.latest().unwrap().0);
        assert!(status.latest().is_none());
    }
}
