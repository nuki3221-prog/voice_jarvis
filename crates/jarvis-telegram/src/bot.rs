use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::api::{Api, CallbackQuery, Error, Message, Update, POLL_SECONDS};
use crate::config::{new_pairing_code, State, Store};
use crate::{CommandInfo, Host};

// Telegram keeps messages while the PC sleeps or is off and delivers them later.
// Anything older than this is not executed
const ACTION_TTL: i64 = 60;
// how long we wait for the number of minutes
const QUESTION_TTL: i64 = 600;
const MAX_MINUTES: u32 = 7 * 24 * 60;
// after this many wrong codes a new one is generated
const MAX_WRONG_CODES: u32 = 5;

// these ask for confirmation first, no matter how they were called
const CMD_SLEEP: &str = "pc_sleep";
const CMD_SHUTDOWN: &str = "pc_shutdown";
const CMD_CANCEL: &str = "pc_shutdown_cancel";
const CMD_NEXT_WINDOW: &str = "window_next";

struct Bot {
    api: Api,
    store: Store,
    host: Arc<dyn Host>,
    // when we asked "in how many minutes"
    shutdown_asked: Option<i64>,
    wrong_codes: u32,
}

// returns only when the token is invalid
pub async fn serve(url: &str, token: &str, store: &Store, host: Arc<dyn Host>) {
    store.set_status(State::Connecting, "");

    let api = match Api::new(url, token) {
        Ok(api) => api,
        Err(e) => {
            error!("Telegram: {}", e);
            return;
        }
    };
    let mut bot = Bot { api, store: store.clone(), host, shutdown_asked: None, wrong_codes: 0 };

    let mut delay = Backoff::new();
    let username = loop {
        match bot.api.get_me().await {
            Ok(me) => break me.username,
            Err(e) if is_invalid_token(&e) => return bot.token_rejected(),
            Err(e) => {
                warn!("Telegram: {}", e);
                delay.wait().await;
            }
        }
    };

    bot.hello().await;

    let mut offset = 0;
    let mut delay = Backoff::new();
    loop {
        match bot.receive(&mut offset).await {
            Ok(updates) => {
                bot.store.set_status(State::Online, &username);
                delay = Backoff::new();

                for raw in updates {
                    match serde_json::from_value::<Update>(raw) {
                        Ok(update) => bot.handle(update).await,
                        Err(e) => warn!("Telegram: skipped an update: {}", e),
                    }
                }
            }
            Err(e) if is_invalid_token(&e) => return bot.token_rejected(),
            Err(e) => {
                warn!("Telegram: {}", e);
                let conflict = matches!(e, Error::Api { code: 409, .. });
                bot.store.set_status(if conflict { State::Conflict } else { State::Connecting }, &username);
                delay.wait().await;
            }
        }
    }
}

fn is_invalid_token(e: &Error) -> bool {
    matches!(e, Error::Api { code: 401 | 404, .. })
}

struct Backoff(u64);

impl Backoff {
    fn new() -> Self {
        Self(2)
    }

    async fn wait(&mut self) {
        tokio::time::sleep(Duration::from_secs(self.0)).await;
        self.0 = (self.0 * 2).min(60);
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn is_old(date: i64) -> bool {
    now() - date > ACTION_TTL
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn button(text: &str, data: &str) -> Value {
    json!({"text": text, "callback_data": data})
}

fn keyboard(rows: Vec<Vec<Value>>) -> Value {
    json!({ "inline_keyboard": rows })
}

fn no_keyboard() -> Value {
    keyboard(Vec::new())
}

impl Bot {
    fn l<'a>(&self, en: &'a str, ru: &'a str) -> &'a str {
        if self.host.is_russian() { ru } else { en }
    }

    // host methods may block (scripts, processes)
    async fn on_host<T: Send + 'static>(&self, f: impl FnOnce(&dyn Host) -> T + Send + 'static) -> Option<T> {
        let host = self.host.clone();
        match tokio::task::spawn_blocking(move || f(host.as_ref())).await {
            Ok(result) => Some(result),
            Err(e) => {
                error!("Telegram: {}", e);
                None
            }
        }
    }

    async fn send(&self, chat: i64, text: &str, keyboard: Value) {
        if let Err(e) = self.api.send(chat, text, keyboard).await {
            warn!("Telegram: could not send a message: {}", e);
        }
    }

    async fn edit(&self, chat: i64, message: i64, text: &str, keyboard: Value) {
        if let Err(e) = self.api.edit(chat, message, text, keyboard).await {
            warn!("Telegram: could not edit a message: {}", e);
        }
    }

    // Telegram repeats an update until the next request confirms it. So it is confirmed
    // before execution: otherwise a command that restarts Jarvis would run again and again
    async fn receive(&self, offset: &mut i64) -> Result<Vec<Value>, Error> {
        let mut updates = self.api.get_updates(*offset, POLL_SECONDS).await?;
        let mut fresh = updates.len();

        while fresh > 0 {
            for id in updates.iter().filter_map(|u| u["update_id"].as_i64()) {
                *offset = (*offset).max(id + 1);
            }
            match self.api.get_updates(*offset, 0).await {
                Ok(more) => {
                    fresh = more.len();
                    updates.extend(more);
                }
                Err(e) => {
                    warn!("Telegram: could not confirm updates: {}", e);
                    break;
                }
            }
        }
        Ok(updates)
    }

    fn token_rejected(&self) {
        error!("Telegram: the bot token is invalid");
        self.store.set_status(State::InvalidToken, "");
    }

    async fn hello(&self) {
        let commands = [
            ("menu", self.l("Main menu", "Главное меню")),
            ("commands", self.l("Commands", "Список команд")),
            ("shutdown", self.l("Shut down the PC in N minutes", "Выключить ПК через N минут")),
            ("cancel", self.l("Cancel shutdown", "Отменить выключение")),
            ("sleep", self.l("Put the PC to sleep", "Усыпить ПК")),
            ("alttab", self.l("Next window", "Следующее окно")),
            ("help", self.l("How it works", "Как это работает")),
        ];
        if let Err(e) = self.api.set_commands(&commands).await {
            warn!("Telegram: could not set commands: {}", e);
        }

        let owner = self.store.load().owner_id;
        if owner != 0 {
            let text = self.l(
                "🟢 <b>J.A.R.V.I.S. ONLINE</b>\nAll systems nominal, sir.",
                "🟢 <b>J.A.R.V.I.S. НА СВЯЗИ</b>\nВсе системы в норме, сэр.",
            );
            self.send(owner, text, self.menu_keyboard()).await;
        }
    }

    async fn handle(&mut self, update: Update) {
        if let Some(message) = update.message {
            self.on_message(message).await;
        } else if let Some(callback) = update.callback_query {
            self.on_button(callback).await;
        }
    }

    // ### ACCESS

    async fn on_message(&mut self, message: Message) {
        let Some(user) = message.from.as_ref().map(|u| u.id) else { return };
        let Some(text) = message.text.as_deref().map(str::trim) else { return };

        // in a group other people would see the answers
        if message.chat.kind != "private" {
            return;
        }

        let owner = self.store.load().owner_id;
        if owner == 0 {
            self.pair(message.chat.id, user, text).await;
        } else if owner == user {
            self.on_owner_text(message.chat.id, message.date, text).await;
        } else {
            warn!("Telegram: access attempt from a stranger: {}", user);
        }
    }

    async fn pair(&mut self, chat: i64, user: i64, text: &str) {
        // "123456" or "/start 123456"
        let code = text.strip_prefix("/start").unwrap_or(text).trim();
        let expected = self.store.load().pairing_code;

        if !expected.is_empty() && code == expected {
            let saved = self.store.update(|c| {
                c.owner_id = user;
                c.pairing_code.clear();
            });
            if let Err(e) = saved {
                error!("Telegram: {}", e);
                return;
            }
            info!("Telegram: owner linked");
            let text = self.l(
                "🟢 <b>LINK ESTABLISHED</b>\n\nWelcome, sir. From now on this computer answers only to you.",
                "🟢 <b>СВЯЗЬ УСТАНОВЛЕНА</b>\n\nДобро пожаловать, сэр. Теперь этот компьютер подчиняется только вам.",
            );
            self.send(chat, text, self.menu_keyboard()).await;
            return;
        }

        if !code.is_empty() {
            self.wrong_codes += 1;
            if self.wrong_codes >= MAX_WRONG_CODES {
                warn!("Telegram: too many wrong codes, the code is replaced");
                self.wrong_codes = 0;
                if let Err(e) = self.store.update(|c| c.pairing_code = new_pairing_code()) {
                    error!("Telegram: {}", e);
                }
            }
        }

        let text = self.l(
            "🔐 <b>J.A.R.V.I.S. is waiting to be linked</b>\n\nSend the 6-digit code shown in the app settings on your computer.",
            "🔐 <b>J.A.R.V.I.S. ждёт привязки</b>\n\nОтправьте 6-значный код из настроек программы на компьютере.",
        );
        self.send(chat, text, no_keyboard()).await;
    }

    // ### OWNER

    async fn on_owner_text(&mut self, chat: i64, date: i64, text: &str) {
        if let Some(command) = text.strip_prefix('/') {
            let name = command.split(|c: char| c.is_whitespace() || c == '@').next().unwrap_or("");
            let asked = self.shutdown_asked.take().is_some();

            match name.to_lowercase().as_str() {
                "commands" => self.send(chat, self.groups_text(), self.groups_keyboard()).await,
                "shutdown" => self.ask_shutdown(chat).await,
                "cancel" => self.cancel_shutdown(chat, asked).await,
                "sleep" => self.ask_sleep(chat).await,
                "alttab" => {
                    if !is_old(date) {
                        self.run_and_report(chat, CMD_NEXT_WINDOW, None).await;
                    }
                }
                "help" => self.send(chat, self.help_text(), no_keyboard()).await,
                _ => self.send(chat, self.menu_text(), self.menu_keyboard()).await,
            }
            return;
        }

        if let Some(asked) = self.shutdown_asked {
            self.on_minutes(chat, date, asked, text).await;
            return;
        }

        if is_old(date) {
            let text = self.l(
                "⌛ This message arrived too late, I did nothing. Please repeat it.",
                "⌛ Сообщение пришло с опозданием, я ничего не сделал. Повторите его.",
            );
            self.send(chat, text, no_keyboard()).await;
            return;
        }

        // the same words as by voice
        let phrase = text.to_lowercase();
        let found = {
            let phrase = phrase.clone();
            self.on_host(move |h| h.find(&phrase)).await.flatten()
        };
        match found {
            Some(command) => self.start(chat, &command.id, Some(phrase)).await,
            None => {
                let text = self.l(
                    "I do not know this command. Choose one from the list 👇",
                    "Такой команды я не знаю. Выберите из списка 👇",
                );
                self.send(chat, text, self.menu_keyboard()).await;
            }
        }
    }

    async fn on_button(&mut self, callback: CallbackQuery) {
        let owner = self.store.load().owner_id;
        if owner == 0 || callback.from.id != owner {
            return;
        }
        let Some(message) = callback.message.as_ref() else { return };
        if message.chat.kind != "private" {
            return;
        }
        let (chat, message) = (message.chat.id, message.message_id);
        let (action, arg) = callback.data.split_once(':').unwrap_or((&callback.data, ""));

        let command = (action == "run").then(|| self.command(arg)).flatten();
        let note = command.as_ref().map(|c| format!("▶ {}", c.title)).unwrap_or_default();

        // a press has no date. Telegram refuses to confirm old ones, and that is
        // how we know that it waited while the PC was asleep
        let fresh = match self.api.answer(&callback.id, &note).await {
            Ok(()) => true,
            Err(e) => {
                warn!("Telegram: button press skipped: {}", e);
                false
            }
        };

        // any other button means the question about minutes is dropped
        let asked = self.shutdown_asked.take().is_some();

        match action {
            "menu" => self.edit(chat, message, self.menu_text(), self.menu_keyboard()).await,
            "groups" => self.edit(chat, message, self.groups_text(), self.groups_keyboard()).await,
            "group" => {
                let title = format!("<b>{}</b>", escape(&self.group_title(arg)));
                self.edit(chat, message, &title, self.group_keyboard(arg)).await
            }
            "run" if fresh => {
                if let Some(command) = command {
                    self.run_quietly(chat, &command.id).await;
                }
            }
            "ask_sleep" => self.ask_sleep(chat).await,
            "ask_shutdown" => self.ask_shutdown(chat).await,
            "abort" if fresh => self.cancel_shutdown(chat, asked).await,
            "no" => {
                let text = self.l("✖ Cancelled.", "✖ Отменено.");
                self.edit(chat, message, text, no_keyboard()).await
            }
            "sleep" => self.sleep(chat, message, arg.parse().unwrap_or(0), fresh).await,
            _ => {}
        }
    }

    // ### COMMANDS

    fn command(&self, id: &str) -> Option<CommandInfo> {
        self.host.commands().into_iter().find(|c| c.id == id)
    }

    // sleep and shutdown go through a confirmation
    async fn start(&mut self, chat: i64, id: &str, phrase: Option<String>) {
        match id {
            CMD_SLEEP => self.ask_sleep(chat).await,
            CMD_SHUTDOWN => self.ask_shutdown(chat).await,
            CMD_CANCEL => self.cancel_shutdown(chat, false).await,
            _ => self.run_and_report(chat, id, phrase).await,
        }
    }

    async fn run(&self, id: &str, phrase: Option<String>) -> Result<(), String> {
        info!("Telegram: command {}", id);
        let id = id.to_string();
        self.on_host(move |h| h.run(&id, phrase.as_deref())).await
            .unwrap_or_else(|| Err("internal error".into()))
    }

    // the button already showed what is running, so only an error is reported
    async fn run_quietly(&self, chat: i64, id: &str) {
        if let Err(e) = self.run(id, None).await {
            self.report_error(chat, &e).await;
        }
    }

    async fn run_and_report(&self, chat: i64, id: &str, phrase: Option<String>) {
        match self.run(id, phrase).await {
            Ok(()) => {
                let title = self.command(id).map(|c| c.title).unwrap_or_else(|| id.to_string());
                self.send(chat, &format!("▶ {}", escape(&title)), no_keyboard()).await;
            }
            Err(e) => self.report_error(chat, &e).await,
        }
    }

    async fn report_error(&self, chat: i64, error: &str) {
        error!("Telegram: {}", error);
        let title = self.l("⚠️ <b>It did not work.</b>", "⚠️ <b>Не получилось.</b>");
        self.send(chat, &format!("{}\n<code>{}</code>", title, escape(error)), no_keyboard()).await;
    }

    // ### POWER

    async fn ask_sleep(&self, chat: i64) {
        let text = self.l(
            "🌙 <b>Put the computer to sleep?</b>\nIt will be out of reach from Telegram until you wake it up.",
            "🌙 <b>Усыпить компьютер?</b>\nДо пробуждения он будет недоступен из Telegram.",
        );
        let buttons = keyboard(vec![vec![
            button(self.l("🌙 Yes, sleep", "🌙 Да, спать"), &format!("sleep:{}", now())),
            button(self.l("✖ Cancel", "✖ Отмена"), "no"),
        ]]);
        self.send(chat, text, buttons).await;
    }

    async fn sleep(&self, chat: i64, message: i64, asked: i64, fresh: bool) {
        if !fresh || is_old(asked) {
            let text = self.l(
                "⌛ This confirmation has expired. Press “🌙 Sleep” again.",
                "⌛ Подтверждение устарело. Нажмите «🌙 Сон» ещё раз.",
            );
            return self.edit(chat, message, text, no_keyboard()).await;
        }

        let text = self.l(
            "🌙 <b>Going to sleep.</b> Good night, sir.",
            "🌙 <b>Засыпаю.</b> Доброй ночи, сэр.",
        );
        self.edit(chat, message, text, no_keyboard()).await;
        self.run_quietly(chat, CMD_SLEEP).await;
    }

    async fn ask_shutdown(&mut self, chat: i64) {
        self.shutdown_asked = Some(now());
        let text = self.l(
            "⏻ <b>In how many minutes should the PC shut down?</b>\nSend a number, 0 means right now. Programs will be closed, so save your work.",
            "⏻ <b>Через сколько минут выключить компьютер?</b>\nОтправьте число, 0 — сразу. Программы закроются, сохраните работу.",
        );
        self.send(chat, text, self.cancel_question()).await;
    }

    fn cancel_question(&self) -> Value {
        keyboard(vec![vec![button(self.l("✖ Cancel", "✖ Отмена"), "no")]])
    }

    async fn on_minutes(&mut self, chat: i64, date: i64, asked: i64, text: &str) {
        if is_old(date) || now() - asked > QUESTION_TTL {
            self.shutdown_asked = None;
            let text = self.l(
                "⌛ This question has expired. Press “⏻ Shut down” again.",
                "⌛ Вопрос устарел. Нажмите «⏻ Выключить» ещё раз.",
            );
            return self.send(chat, text, no_keyboard()).await;
        }

        let digits = text.chars().all(|c| c.is_ascii_digit());
        let minutes = text.parse::<u32>().ok().filter(|m| digits && *m <= MAX_MINUTES);
        let Some(minutes) = minutes else {
            let text = format!("{} {}.", self.l(
                "❗️ Please send a number of minutes from 0 to",
                "❗️ Введите число минут от 0 до",
            ), MAX_MINUTES);
            return self.send(chat, &text, self.cancel_question()).await;
        };

        self.shutdown_asked = None;
        info!("Telegram: shutdown in {} min", minutes);

        if minutes == 0 {
            // the answer goes first, there may be no time for it later
            let text = self.l(
                "⏻ <b>Shutting down.</b> Until next time, sir.",
                "⏻ <b>Выключаюсь.</b> До связи, сэр.",
            );
            self.send(chat, text, no_keyboard()).await;
        }

        let result = self.on_host(move |h| h.shutdown(minutes * 60)).await
            .unwrap_or_else(|| Err("internal error".into()));
        match result {
            Err(e) => self.report_error(chat, &e).await,
            Ok(()) if minutes > 0 => {
                let at = (chrono::Local::now() + chrono::Duration::minutes(minutes.into())).format("%H:%M");
                let text = if self.host.is_russian() {
                    format!("✅ Выключение через <b>{} мин</b> (в {}).", minutes, at)
                } else {
                    format!("✅ The PC will shut down in <b>{} min</b> (at {}).", minutes, at)
                };
                let abort = button(self.l("✖ Cancel shutdown", "✖ Отменить выключение"), "abort");
                self.send(chat, &text, keyboard(vec![vec![abort]])).await;
            }
            Ok(()) => {}
        }
    }

    async fn cancel_shutdown(&self, chat: i64, asked: bool) {
        let cancelled = self.on_host(|h| h.cancel_shutdown()).await.unwrap_or(false);
        let text = if cancelled {
            self.l("✖ Shutdown cancelled, the PC stays on.", "✖ Выключение отменено, компьютер продолжает работать.")
        } else if asked {
            self.l("✖ Cancelled: no shutdown was set.", "✖ Отменено: выключение не назначено.")
        } else {
            self.l("There is no active shutdown timer.", "Активного таймера выключения нет.")
        };
        self.send(chat, text, no_keyboard()).await;
    }

    // ### MENU

    fn menu_text(&self) -> &'static str {
        self.l(
            "🛰 <b>J.A.R.V.I.S.</b>\nChoose an action or write a command in words, as you would say it.",
            "🛰 <b>J.A.R.V.I.S.</b>\nВыберите действие или напишите команду словами, как сказали бы вслух.",
        )
    }

    fn help_text(&self) -> &'static str {
        self.l(
            "❔ <b>HOW IT WORKS</b>\nThe bot runs the same commands as your voice. Press a button or just write, for example, “open browser”.\n\n• /menu: main menu\n• /commands: all commands\n• /shutdown: shut the PC down in N minutes\n• /cancel: cancel the shutdown\n• /sleep: put the PC to sleep\n• /alttab: next window\n\nOnly you can use this bot.",
            "❔ <b>КАК ЭТО РАБОТАЕТ</b>\nБот выполняет те же команды, что и голос. Нажмите кнопку или просто напишите, например: «открой браузер».\n\n• /menu — главное меню\n• /commands — все команды\n• /shutdown — выключить ПК через N минут\n• /cancel — отменить выключение\n• /sleep — усыпить ПК\n• /alttab — следующее окно\n\nПользоваться ботом можете только вы.",
        )
    }

    fn menu_keyboard(&self) -> Value {
        keyboard(vec![
            vec![button(self.l("📋 Commands", "📋 Команды"), "groups")],
            vec![
                button(self.l("⏻ Shut down", "⏻ Выключить"), "ask_shutdown"),
                button(self.l("✖ Cancel shutdown", "✖ Отмена выключения"), "abort"),
            ],
            vec![
                button(self.l("🌙 Sleep", "🌙 Сон"), "ask_sleep"),
                button("⇄ Alt+Tab", &format!("run:{}", CMD_NEXT_WINDOW)),
            ],
        ])
    }

    fn groups_text(&self) -> &'static str {
        self.l("📋 <b>COMMANDS</b>", "📋 <b>КОМАНДЫ</b>")
    }

    // power has its own buttons with a confirmation
    fn listed_commands(&self) -> Vec<CommandInfo> {
        self.host.commands().into_iter()
            .filter(|c| ![CMD_SLEEP, CMD_SHUTDOWN, CMD_CANCEL].contains(&c.id.as_str()))
            .collect()
    }

    fn groups_keyboard(&self) -> Value {
        let mut groups: Vec<String> = self.listed_commands().into_iter().map(|c| c.group).collect();
        groups.sort();
        groups.dedup();

        let buttons: Vec<Value> = groups.iter()
            .map(|g| button(&self.group_title(g), &format!("group:{}", g)))
            .collect();
        let mut rows: Vec<Vec<Value>> = buttons.chunks(2).map(|row| row.to_vec()).collect();
        rows.push(vec![button(self.l("← Menu", "← Меню"), "menu")]);
        keyboard(rows)
    }

    fn group_keyboard(&self, group: &str) -> Value {
        let mut rows: Vec<Vec<Value>> = self.listed_commands().iter()
            .filter(|c| c.group == group)
            .map(|c| vec![button(&c.title, &format!("run:{}", c.id))])
            .collect();
        rows.push(vec![button(self.l("← Back", "← Назад"), "groups")]);
        keyboard(rows)
    }

    fn group_title(&self, group: &str) -> String {
        let (en, ru) = match group {
            "browser" => ("🌐 Browser", "🌐 Браузер"),
            "calculator" => ("🧮 Calculator", "🧮 Калькулятор"),
            "jarvis" => ("🤖 Jarvis", "🤖 Джарвис"),
            "media" => ("🎵 Media", "🎵 Музыка"),
            "power" => ("⏻ Power", "⏻ Питание"),
            "steam" => ("🎮 Steam", "🎮 Steam"),
            "volume" => ("🔊 Volume", "🔊 Звук"),
            "windows" => ("🖥 Windows", "🖥 Windows"),
            other => return other.to_string(),
        };
        self.l(en, ru).to_string()
    }
}
