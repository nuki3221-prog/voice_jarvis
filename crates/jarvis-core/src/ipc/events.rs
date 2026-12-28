use serde::{Deserialize, Serialize};

// Events sent from jarvis-app to GUI
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum IpcEvent {
    // Wake word detected, starting to listen
    WakeWordDetected,
    
    // Actively listening for command
    Listening,

    // A phrase has ended, he works out what it means, does it and answers
    Processing,

    // The command is done, the next one needs no name
    Waiting,
    
    // Speech recognized
    SpeechRecognized { text: String },
    
    // Command was executed
    CommandExecuted { id: String, success: bool },
    
    // Returned to idle state
    Idle,
    
    // Error occurred
    Error { message: String },
    
    // App started
    Started,
    
    // App is shutting down
    Stopping,
    
    // Pong response
    Pong,

    // request GUI to reveal/focus window
    RevealWindow,

    // Answer to GetInfo: commands, voices, microphones and settings
    Info { info: serde_json::Value },

    // The microphone is ignored / heard again
    Muted { muted: bool },

    // Which microphone is in use and which chosen one is not connected, both may be empty
    Microphone { using: String, missing: String },

    // Answer to Find, null if there is no such command
    Found { request: u64, command: Option<serde_json::Value> },

    // Answer to Run and SetSettings
    Finished { request: u64, error: Option<String> },
}

// Actions sent from GUI to jarvis-app
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum IpcAction {
    // Request graceful shutdown
    Stop,
    
    // Reload commands from disk
    ReloadCommands,
    
    // Start again with the settings saved on disk
    Restart,

    // Ping to check connection
    Ping,
    
    // Mute/unmute listening
    SetMuted { muted: bool },

    // Execute text command
    TextCommand { text: String },

    // The next ones are for a program that has the assistant built in, see engine.rs
    GetInfo,

    // Which command is meant, without running it
    Find { request: u64, text: String },

    // Run a command by id, `text` gives it a number or words
    Run {
        request: u64,
        id: String,
        #[serde(default)]
        text: Option<String>,
    },

    SetSettings { request: u64, values: std::collections::HashMap<String, String> },

    PreviewVoice { voice: String },

    // Make a remark about an event, see [events] in voice.toml
    // `asked`: it is an answer, so it is heard over a film too. Otherwise "Busy" means "later"
    Say {
        request: u64,
        event: String,
        #[serde(default)]
        asked: bool,
    },

    // An answer made of recorded words, see words.rs. An error if some word was never recorded
    Speak { request: u64, text: String },
}