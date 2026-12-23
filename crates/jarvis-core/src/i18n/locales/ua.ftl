# ### APP INFO
app-name = JARVIS
app-description = Голосовий асистент

# ### TRAY MENU
tray-restart = Перезапустити
tray-settings = Налаштування
tray-exit = Вихід
tray-tooltip = JARVIS - Голосовий асистент
tray-language = Мова
tray-voice = Голос
tray-wake-word = Рушій детекції
tray-noise-suppression = Шумозаглушення
tray-vad = Детекцiя голосу (VAD)
tray-gain-normalizer = Нормалізація гучності

# ### HEADER
header-commands = КОМАНДИ
header-settings = НАЛАШТУВАННЯ

# ### SEARCH
search-placeholder = Введіть команду вручну або скажіть «Джарвіс» ...

# ### MAIN PAGE
assistant-not-running = АСИСТЕНТ НЕ ЗАПУЩЕНО
assistant-offline-hint = Налаштувати його можна не запускаючи.
btn-start = ЗАПУСТИТИ
btn-starting = ЗАПУСК...

# ### STATUS
status-disconnected = Відключено
status-standby = Очікування
status-listening = Слухаю...
status-processing = Обробка...

# ### STATS
stats-microphone = МІКРОФОН
stats-neural-networks = НЕЙРОМЕРЕЖІ
stats-resources = РЕСУРСИ
stats-system-default = Системний
stats-not-selected = Не вибрано
stats-loading = Завантаження...

# ### FOOTER
footer-author = Автор проєкту
footer-telegram = Наш телеграм канал
footer-github = Github репозиторій проєкту
footer-support = Підтримати проєкт на

# ### SETTINGS
settings-title = Налаштування
settings-general = Основні
settings-autostart = Запускати разом із Windows
settings-autostart-desc = Джарвіс сам увімкнеться після входу у Windows і слухатиме у фоні. Вікно при цьому не відкривається.
settings-autostart-error = Не вдалося змінити автозапуск
settings-devices = Пристрої
settings-neural-networks = Нейромережі
settings-audio = Аудіо
settings-recognition = Розпізнавання
settings-about = Про програму
settings-language = Мова
settings-microphone = Мікрофон
settings-microphone-desc = Його буде слухати асистент.
settings-mic-default = За замовчуванням (Система)
settings-voice = Голос асистента
settings-voice-desc =
    Не всі команди працюють з усіма звуковими пакетами.
    Натисніть, щоб прослухати як звучить голос.
settings-wake-word-engine = Рушій активації
settings-wake-word-desc = Виберіть нейромережу для розпізнавання активаційної фрази.
settings-stt-engine = Розпізнавання мовлення
settings-intent-engine = Визначення наміру
settings-intent-engine-desc = Виберіть нейромережу для розпізнавання команд.
settings-noise-suppression = Шумозаглушення
settings-noise-suppression-desc = Зменшує фоновий шум. Може негативно впливати на розпізнавання.
settings-vad = Визначення голосу (VAD)
settings-vad-desc = Пропускає тишу, економить ресурси CPU.
settings-gain-normalizer = Нормалізація гучності
settings-gain-normalizer-desc = Автоматично регулює рівень гучності.
settings-api-keys = API Ключі
settings-save = Зберегти
settings-cancel = Скасувати
settings-back = Назад
settings-enabled = Увімкнено
settings-disabled = Вимкнено

# settings - beta notice
settings-beta-title = БЕТА версія!
settings-beta-desc = Частина функцій може працювати некоректно.
settings-beta-feedback = Повідомляйте про всі знайдені баги в
settings-beta-bot = наш телеграм бот
settings-open-logs = Відкрити папку з логами

# settings - picovoice
settings-attention = Увага!
settings-picovoice-warning = Ця нейромережа працює не у всіх!
settings-picovoice-waiting = Ми чекаємо офіційного патча від розробників.
settings-picovoice-key-desc = Введіть сюди свій ключ Picovoice. Він видається безкоштовно при реєстрації в
settings-picovoice-key = Ключ Picovoice

# settings - vosk
settings-auto-detect = Авто-визначення
settings-vosk-model = Модель розпізнавання мовлення (Vosk)
settings-vosk-model-desc =
    Виберіть модель Vosk для розпізнавання мовлення.
    Ви можете завантажити моделі тут: https://alphacephei.com/vosk/models
settings-models-not-found = Моделі не знайдено
settings-models-hint = Помістіть моделі Vosk в папку resources/vosk

# settings - openai
settings-openai-key = Ключ OpenAI
settings-openai-not-supported = Наразі ChatGPT не підтримується. Він буде доданий у наступних оновленнях.

# ### COMMANDS PAGE
commands-title = Команди
commands-search = Пошук команд...
commands-count = { $count } команд
commands-confirm = Точно?
commands-hint = Натисніть ▶, щоб виконати команду, або скажіть «Джарвіс» і будь-яку з фраз.
commands-offline = Джарвіс вимкнений: запустіть його, щоб виконувати команди кнопкою.
commands-empty = Нічого не знайдено
commands-number = число
commands-text = текст
commands-more = ще фрази

# ### ERRORS
error-generic = Сталася помилка
error-connection = Помилка підключення
error-not-found = Не знайдено

# ### NOTIFICATIONS
notification-saved = Налаштування збережено!
notification-error = Помилка
notification-assistant-started = Асистент запущено
notification-assistant-stopped = Асистент зупинено

# SLOTS EXTRACTION
settings-slot-engine = Витяг параметрів
settings-slot-engine-desc = Витягує параметри з голосових команд (напр. назва міста, число).
settings-gliner-model = Модель GLiNER ONNX
settings-gliner-model-desc = 
    Оберіть варіант моделі.
    Квантизовані моделі (int8, uint8) швидші, але менш точні.
settings-gliner-models-hint = Моделі GLiNER не знайдено.

# ETC
search-error-not-running = Асистент не запущено
search-error-failed = Не вдалося виконати команду
settings-no-voices = Голоси не знайдено

# TELEGRAM
telegram-tab = Telegram
telegram-desc = Керування цим ПК з телефону. Бот виконує ті самі команди, що й голос.
telegram-enabled = Бот увімкнено
telegram-disabled = Бот вимкнено
telegram-one-bot = Спочатку закрийте старого Telegram-бота: з одним токеном може працювати лише одна програма.
telegram-token = Токен бота
telegram-token-desc = Його видає @BotFather у Telegram.
telegram-token-saved = Токен збережено. Введіть новий, щоб замінити
telegram-token-save = Зберегти токен
telegram-import = Взяти зі старого бота (config.json)
telegram-code = Код прив'язки
telegram-code-desc = Надішліть цей код своєму боту в Telegram. Після цього він слухатиметься лише вас.
telegram-linked = Бот слухається лише вас.
telegram-unlink = Відв'язати телефон
telegram-state-not-running = Запустіть Джарвіса: бот працює, поки він увімкнений.
telegram-state-off = Вимкнено
telegram-state-connecting = Підключаюся до Telegram...
telegram-state-online = На зв'язку
telegram-state-conflict = Цей токен використовує інша програма. Закрийте старого бота.
telegram-state-invalid-token = Telegram не приймає цей токен.
telegram-error-token = Це не схоже на токен бота.
telegram-error-import = У цьому файлі немає токена бота.
telegram-error-save = Не вдалося зберегти налаштування.
telegram-panel = Панель керування на телефоні
telegram-panel-desc = Екран, миша, клавіатура, файли та програми просто в Telegram. Зв'язок іде через інтернет, через Cloudflare. Увійти може лише прив'язаний телефон.
telegram-panel-off = Запуститься разом із ботом.
telegram-panel-starting = Отримую адресу, це може тривати кілька хвилин...
telegram-panel-online = Панель готова: кнопка поруч із полем повідомлення в чаті з ботом.
telegram-panel-no-cloudflared = Поруч із jarvis-app.exe немає cloudflared.exe, без нього панель не вийде в мережу.
telegram-panel-rate-limited = Cloudflare просить зачекати: наступна спроба через 10 хвилин.
