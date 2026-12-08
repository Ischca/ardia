use std::fmt::Display;
use std::future::Future;
use std::path::PathBuf;

pub async fn chosen_path<E: Display>(
    answer: impl Future<Output = Result<anyhow::Result<Option<Vec<PathBuf>>>, E>>,
    picker: &str,
) -> Option<PathBuf> {
    match answer.await {
        Ok(Ok(paths)) => paths?.into_iter().next(),
        Ok(Err(error)) => {
            log::error!("the {picker} picker failed: {error:#}");
            None
        }
        Err(error) => {
            log::error!("the {picker} picker closed without an answer: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::chosen_path;
    use futures::executor::block_on;
    use std::path::PathBuf;

    fn answer(
        answer: Result<anyhow::Result<Option<Vec<PathBuf>>>, &'static str>,
    ) -> Option<PathBuf> {
        block_on(chosen_path(async { answer }, "test"))
    }

    #[test]
    fn picks_the_first_chosen_path() {
        let chosen = vec![PathBuf::from("bookmarks.html"), PathBuf::from("other.html")];
        assert_eq!(
            answer(Ok(Ok(Some(chosen)))),
            Some(PathBuf::from("bookmarks.html"))
        );
    }

    #[test]
    fn cancelled_failed_and_dropped_pickers_choose_nothing() {
        assert_eq!(answer(Ok(Ok(None))), None);
        assert_eq!(answer(Ok(Ok(Some(Vec::new())))), None);
        assert_eq!(answer(Ok(Err(anyhow::anyhow!("Show failed")))), None);
        assert_eq!(answer(Err("canceled")), None);
    }
}
