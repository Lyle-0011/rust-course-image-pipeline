use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionState {
    OnTime,
    GracePeriod,
    Closed,
}

#[derive(Debug, Deserialize)]
pub struct CourseImageRequest {
    pub course_id: String,
    pub learner_id: String,
    pub filename: String,
    pub content_type: String,
    pub bytes: u64,
    pub submitted_at_epoch: u64,
    pub deadline_epoch: u64,
    pub grace_seconds: u64,
}

impl CourseImageRequest {
    pub fn submission_state(&self) -> SubmissionState {
        if self.submitted_at_epoch <= self.deadline_epoch {
            SubmissionState::OnTime
        } else if self.submitted_at_epoch <= self.deadline_epoch.saturating_add(self.grace_seconds)
        {
            SubmissionState::GracePeriod
        } else {
            SubmissionState::Closed
        }
    }

    pub fn object_key(&self) -> String {
        let clean = self
            .filename
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>();
        format!(
            "courses/{}/learners/{}/{}",
            self.course_id, self.learner_id, clean
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(submitted_at_epoch: u64) -> CourseImageRequest {
        CourseImageRequest {
            course_id: "rust-101".into(),
            learner_id: "learner-7".into(),
            filename: "diagram final.png".into(),
            content_type: "image/png".into(),
            bytes: 120_000,
            submitted_at_epoch,
            deadline_epoch: 1_000,
            grace_seconds: 60,
        }
    }

    #[test]
    fn educator_report_distinguishes_deadline_windows() {
        assert_eq!(request(1_000).submission_state(), SubmissionState::OnTime);
        assert_eq!(
            request(1_030).submission_state(),
            SubmissionState::GracePeriod
        );
        assert_eq!(request(1_061).submission_state(), SubmissionState::Closed);
        assert_eq!(
            request(900).object_key(),
            "courses/rust-101/learners/learner-7/diagram_final.png"
        );
    }
}
