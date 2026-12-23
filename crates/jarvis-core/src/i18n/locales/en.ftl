# ### APP INFO
app-name = JARVIS
app-description = Voice Assistant

# ### TRAY MENU
tray-restart = Restart
tray-settings = Settings
tray-exit = Exit
tray-tooltip = JARVIS - Voice Assistant
tray-language = Language
tray-voice = Voice
tray-wake-word = Wake Word Engine
tray-noise-suppression = Noise Suppression
tray-vad = Voice Activity Detection
tray-gain-normalizer = Gain Normalizer

# ### HEADER
header-commands = COMMANDS
header-settings = SETTINGS

# ### SEARCH
search-placeholder = Enter a command manually or say «Jarvis» ...

# ### MAIN PAGE
assistant-not-running = ASSISTANT NOT RUNNING
assistant-offline-hint = You can configure it without starting.
btn-start = START
btn-starting = STARTING...

# ### STATUS
status-disconnected = Disconnected
status-standby = Standby
status-listening = Listening...
status-processing = Processing...

# ### STATS
stats-microphone = MICROPHONE
stats-neural-networks = NEURAL NETWORKS
stats-resources = RESOURCES
stats-system-default = System Default
stats-not-selected = Not selected
stats-loading = Loading...

# ### FOOTER
footer-author = Project author
footer-telegram = Our Telegram channel
footer-github = Github repository
footer-support = Support the project on

# ### SETTINGS
settings-title = Settings
settings-general = General
settings-autostart = Start with Windows
settings-autostart-desc = Jarvis starts after you sign in to Windows and listens in the background. The window does not open.
settings-autostart-error = Could not change the startup setting
settings-devices = Devices
settings-neural-networks = Neural Networks
settings-audio = Audio
settings-recognition = Recognition
settings-about = About
settings-language = Language
settings-microphone = Microphone
settings-microphone-desc = The assistant will listen to this microphone.
settings-mic-default = Default (System)
settings-voice = Assistant voice
settings-voice-desc =
    Not all commands work with all sound packs.
    Click to listen the preview of sound.
settings-wake-word-engine = Wake word engine
settings-wake-word-desc = Choose the engine for wake word recognition.
settings-stt-engine = Speech recognition
settings-intent-engine = Intent recognition
settings-intent-engine-desc = Select neural network for command recognition.
settings-noise-suppression = Noise suppression
settings-noise-suppression-desc = Reduces background noise. May negatively affect recognition.
settings-vad = Voice detection (VAD)
settings-vad-desc = Skips silence, saves CPU resources.
settings-gain-normalizer = Gain normalizer
settings-gain-normalizer-desc = Automatically adjusts volume level.
settings-api-keys = API Keys
settings-save = Save
settings-cancel = Cancel
settings-back = Back
settings-enabled = Enabled
settings-disabled = Disabled

# settings - beta notice
settings-beta-title = BETA version!
settings-beta-desc = Some features may not work correctly.
settings-beta-feedback = Report all bugs to
settings-beta-bot = our Telegram bot
settings-open-logs = Open logs folder

# settings - picovoice
settings-attention = Attention!
settings-picovoice-warning = This neural network doesn't work for everyone!
settings-picovoice-waiting = We are waiting for an official patch from the developers.
settings-picovoice-key-desc = Enter your Picovoice key here. It is issued for free upon registration at
settings-picovoice-key = Picovoice Key

# settings - vosk
settings-auto-detect = Auto-detect
settings-vosk-model = Speech recognition model (Vosk)
settings-vosk-model-desc =
    Select Vosk model for speech recognition.
    You can download models here: https://alphacephei.com/vosk/models
settings-models-not-found = Models not found
settings-models-hint = Place Vosk models in resources/vosk folder

# settings - openai
settings-openai-key = OpenAI Key
settings-openai-not-supported = ChatGPT is not currently supported. It will be added in future updates.

# ### COMMANDS PAGE
commands-title = Commands
commands-search = Search commands...
commands-count = { $count } commands
commands-confirm = Sure?
commands-hint = Press ▶ to run a command, or say "Jarvis" and any of its phrases.
commands-offline = Jarvis is off: start it to run commands with the button.
commands-empty = Nothing found
commands-number = number
commands-text = text
commands-more = more phrases

# ### ERRORS
error-generic = An error occurred
error-connection = Connection error
error-not-found = Not found

# ### NOTIFICATIONS
notification-saved = Settings saved!
notification-error = Error
notification-assistant-started = Assistant started
notification-assistant-stopped = Assistant stopped

# SLOTS EXTRACTION
settings-slot-engine = Slot extraction
settings-slot-engine-desc = Extract parameters from voice commands (e.g. city name, number).
settings-gliner-model = GLiNER ONNX model
settings-gliner-model-desc =
    Select model variant.
    Smaller quantized models (int8, uint8) are faster but less accurate.
settings-gliner-models-hint = No GLiNER models found.

# ETC
search-error-not-running = Assistant is not running
search-error-failed = Failed to execute command
settings-no-voices = No voices found

# TELEGRAM
telegram-tab = Telegram
telegram-desc = Control this PC from your phone. The bot runs the same commands as your voice.
telegram-enabled = Telegram bot is on
telegram-disabled = Telegram bot is off
telegram-one-bot = Close the old Telegram bot first: only one program can use a token.
telegram-token = Bot token
telegram-token-desc = Get it from @BotFather in Telegram.
telegram-token-saved = Token is saved. Enter a new one to replace it
telegram-token-save = Save token
telegram-import = Take from the old bot (config.json)
telegram-code = Pairing code
telegram-code-desc = Send this code to your bot in Telegram. After that it will answer only to you.
telegram-linked = The bot answers only to you.
telegram-unlink = Unlink the phone
telegram-state-not-running = Start Jarvis: the bot works while it is running.
telegram-state-off = Off
telegram-state-connecting = Connecting to Telegram...
telegram-state-online = Online
telegram-state-conflict = This token is used by another program. Close the old bot.
telegram-state-invalid-token = Telegram does not accept this token.
telegram-error-token = This does not look like a bot token.
telegram-error-import = There is no bot token in this file.
telegram-error-save = Could not save the settings.
telegram-panel = Control panel on the phone
telegram-panel-desc = Screen, mouse, keyboard, files and programs inside Telegram. The connection goes over the internet through Cloudflare. Only the linked phone gets in.
telegram-panel-off = It will start together with the bot.
telegram-panel-starting = Getting an address, this can take a few minutes...
telegram-panel-online = The panel is ready: the button is next to the message field in the bot chat.
telegram-panel-no-cloudflared = cloudflared.exe is missing next to jarvis-app.exe, the panel cannot go online without it.
telegram-panel-rate-limited = Cloudflare asks to wait: the next try is in 10 minutes.
