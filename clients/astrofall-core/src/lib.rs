//! Platform-independent state and presentation types for the AstroFall companion.

use freefall_protocol::BrainEvent;

/// The visual state shown by the Freefall companion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompanionState {
    Idle,
    Listening,
    Thinking,
    Working,
    Waiting,
    Paused,
    Error,
    Done,
}

impl CompanionState {
    /// Maps the labels sent over Freefall's session protocol to the display state.
    /// Unknown labels intentionally resolve to idle, matching the macOS companion.
    pub fn from_label(label: &str) -> Self {
        match label {
            "Listening" => Self::Listening,
            "Thinking" => Self::Thinking,
            "Working" => Self::Working,
            "Waiting for you" => Self::Waiting,
            "Paused" => Self::Paused,
            _ => Self::Idle,
        }
    }

    /// The text shown beside the companion; idle intentionally has no label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "",
            Self::Listening => "Listening",
            Self::Thinking => "Thinking",
            Self::Working => "Working",
            Self::Waiting => "Waiting for you",
            Self::Paused => "Paused",
            Self::Error => "Error",
            Self::Done => "Done",
        }
    }

    /// Whether a task is actively being planned, executed, or awaiting approval.
    pub fn is_busy(self) -> bool {
        matches!(self, Self::Thinking | Self::Working | Self::Waiting)
    }

    /// Freefall's light-palette dot color as an RGB triplet.
    pub fn dot_rgb(self) -> (u8, u8, u8) {
        match self {
            Self::Waiting | Self::Paused => (0xF2, 0xA6, 0x00),
            Self::Error => (0xE3, 0x36, 0x5A),
            Self::Done => (0x1F, 0xA9, 0x71),
            _ => (0xFF, 0x62, 0x33),
        }
    }
}

/// Small presentation model updated from the existing Freefall session protocol.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompanionPresentation {
    state: CompanionState,
}

impl Default for CompanionPresentation {
    fn default() -> Self {
        Self {
            state: CompanionState::Idle,
        }
    }
}

impl CompanionPresentation {
    pub fn state(self) -> CompanionState {
        self.state
    }

    pub fn set_state(&mut self, state: CompanionState) {
        self.state = state;
    }

    /// Apply events that change the companion's state. Other protocol events
    /// are left to their owning UI components.
    pub fn apply_brain_event(&mut self, event: &BrainEvent) -> bool {
        self.state = match event {
            BrainEvent::SessionCreated(_) => CompanionState::Idle,
            BrainEvent::Label(label) => CompanionState::from_label(&label.label),
            BrainEvent::Commands(commands) if !commands.cmds.is_empty() => CompanionState::Working,
            BrainEvent::ConfirmRequest(_) => CompanionState::Waiting,
            BrainEvent::Error(_) => CompanionState::Error,
            _ => return false,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{CompanionPresentation, CompanionState};
    use freefall_protocol::{BrainEvent, Commands, ConfirmRequest, ErrorEvent, LabelUpdated, WireCommand};

    #[test]
    fn protocol_labels_map_to_companion_states() {
        assert_eq!(CompanionState::from_label("Listening"), CompanionState::Listening);
        assert_eq!(CompanionState::from_label("Thinking"), CompanionState::Thinking);
        assert_eq!(CompanionState::from_label("Working"), CompanionState::Working);
        assert_eq!(CompanionState::from_label("Waiting for you"), CompanionState::Waiting);
        assert_eq!(CompanionState::from_label("Paused"), CompanionState::Paused);
        assert_eq!(CompanionState::from_label("whatever"), CompanionState::Idle);
    }

    #[test]
    fn companion_labels_keep_the_existing_display_text() {
        assert_eq!(CompanionState::Idle.label(), "");
        assert_eq!(CompanionState::Waiting.label(), "Waiting for you");
        assert_eq!(CompanionState::Done.label(), "Done");
        assert_eq!(CompanionState::Error.label(), "Error");
    }

    #[test]
    fn only_task_work_and_confirmation_states_are_busy() {
        assert!(CompanionState::Thinking.is_busy());
        assert!(CompanionState::Working.is_busy());
        assert!(CompanionState::Waiting.is_busy());
        assert!(!CompanionState::Idle.is_busy());
        assert!(!CompanionState::Listening.is_busy());
        assert!(!CompanionState::Paused.is_busy());
        assert!(!CompanionState::Done.is_busy());
        assert!(!CompanionState::Error.is_busy());
    }

    #[test]
    fn companion_colors_match_freefall_design_tokens() {
        assert_eq!(CompanionState::Working.dot_rgb(), (0xFF, 0x62, 0x33));
        assert_eq!(CompanionState::Waiting.dot_rgb(), (0xF2, 0xA6, 0x00));
        assert_eq!(CompanionState::Paused.dot_rgb(), (0xF2, 0xA6, 0x00));
        assert_eq!(CompanionState::Error.dot_rgb(), (0xE3, 0x36, 0x5A));
        assert_eq!(CompanionState::Done.dot_rgb(), (0x1F, 0xA9, 0x71));
    }

    #[test]
    fn presentation_tracks_freefall_labels_commands_and_confirmations() {
        let mut presentation = CompanionPresentation::default();
        assert_eq!(presentation.state(), CompanionState::Idle);

        assert!(presentation.apply_brain_event(&BrainEvent::Label(LabelUpdated {
            label: "Listening".into(),
            detail: None,
        })));
        assert_eq!(presentation.state(), CompanionState::Listening);

        assert!(
            presentation.apply_brain_event(&BrainEvent::ConfirmRequest(ConfirmRequest {
                confirm_id: "confirmation-1".into(),
                cmd_id: None,
                summary: "Send message".into(),
                countdown_s: 30.0,
            }))
        );
        assert_eq!(presentation.state(), CompanionState::Waiting);

        assert!(presentation.apply_brain_event(&BrainEvent::Commands(Commands {
            cmds: vec![WireCommand {
                cmd_id: "command-1".into(),
                line: "scroll down".into(),
                seq: None,
                frame_seq: None,
                mode: None,
                target: None,
                element: None,
            }],
            frame_seq: None,
        })));
        assert_eq!(presentation.state(), CompanionState::Working);
    }

    #[test]
    fn errors_update_state_and_non_action_events_leave_it_unchanged() {
        let mut presentation = CompanionPresentation::default();
        presentation.set_state(CompanionState::Listening);
        assert!(!presentation.apply_brain_event(&BrainEvent::Commands(Commands {
            cmds: Vec::new(),
            frame_seq: None,
        })));
        assert_eq!(presentation.state(), CompanionState::Listening);

        assert!(presentation.apply_brain_event(&BrainEvent::Error(ErrorEvent {
            code: "capture".into(),
            message: "Capture stopped".into(),
            speech_fallback: None,
        })));
        assert_eq!(presentation.state(), CompanionState::Error);

        assert!(!presentation.apply_brain_event(&BrainEvent::Other("computer.clock.report".into())));
        assert_eq!(presentation.state(), CompanionState::Error);
    }
}
