# APP INFO
app-name = JARVIS
app-description = Голосовой ассистент

# TRAY MENU
tray-restart = Перезапустить
tray-settings = Настройки
tray-exit = Выход
tray-tooltip = JARVIS - Голосовой ассистент
tray-language = Язык
tray-voice = Голос
tray-wake-word = Движок wake-word
tray-noise-suppression = Шумоподавление
tray-vad = Детекция голоса (VAD)
tray-gain-normalizer = Нормализация громкости

# HEADER
header-commands = КОМАНДЫ
header-settings = НАСТРОЙКИ

# SEARCH
search-placeholder = Введите команду вручную или произнесите «Джарвис» ...

# MAIN PAGE
assistant-not-running = АССИСТЕНТ НЕ ЗАПУЩЕН
assistant-offline-hint = Настроить его можно не запуская.
btn-start = ЗАПУСТИТЬ
btn-starting = ЗАПУСК...

# STATUS
status-disconnected = Отключен
status-standby = Ожидание
status-listening = Слушаю...
status-processing = Обработка...

# STATS
stats-microphone = МИКРОФОН
stats-neural-networks = НЕЙРОСЕТИ
stats-resources = РЕСУРСЫ
stats-system-default = Системный
stats-not-selected = Не выбран
stats-loading = Загрузка...

# FOOTER
footer-author = Автор проекта
footer-telegram = Наш телеграм канал
footer-github = Github репозиторий проекта
footer-support = Поддержать проект на

# SETTINGS
settings-title = Настройки
settings-general = Основные
settings-autostart = Запускать вместе с Windows
settings-autostart-desc = Джарвис сам включится после входа в Windows и будет слушать в фоне. Окно при этом не открывается.
settings-autostart-error = Не удалось изменить автозапуск
settings-devices = Устройства
settings-neural-networks = Нейросети
settings-audio = Аудио
settings-recognition = Распознавание
settings-about = О программе
settings-language = Язык
settings-microphone = Микрофон
settings-microphone-desc = Его будет слушать ассистент.
settings-mic-default = По умолчанию (Система)
settings-voice = Голос ассистента
settings-voice-desc =
    Не все команды работают со всеми звуковыми пакетами.
    Кликните, чтобы прослушать как звучит голос.
settings-wake-word-engine = Движок активации
settings-wake-word-desc = Выберите нейросеть для распознавания активационной фразы.
settings-stt-engine = Распознавание речи
settings-intent-engine = Определение намерения
settings-intent-engine-desc = Выберите нейросеть для распознавания команд.
settings-noise-suppression = Шумоподавление
settings-noise-suppression-desc = Уменьшает фоновый шум. Может негативно влиять на распознавание.
settings-vad = Определение голоса (VAD)
settings-vad-desc = Пропускает тишину, экономит ресурсы CPU.
settings-gain-normalizer = Нормализация громкости
settings-gain-normalizer-desc = Автоматически регулирует уровень громкости.
settings-api-keys = API Ключи
settings-save = Сохранить
settings-cancel = Отмена
settings-back = Назад
settings-enabled = Включено
settings-disabled = Отключено

# settings - beta notice
settings-beta-title = БЕТА версия!
settings-beta-desc = Часть функций может работать некорректно.
settings-beta-feedback = Сообщайте обо всех найденных багах в
settings-beta-bot = наш телеграм бот
settings-open-logs = Открыть папку с логами

# settings - picovoice
settings-attention = Внимание!
settings-picovoice-warning = Эта нейросеть работает не у всех!
settings-picovoice-waiting = Мы ждем официального патча от разработчиков.
settings-picovoice-key-desc = Введите сюда свой ключ Picovoice. Он выдается бесплатно при регистрации в
settings-picovoice-key = Ключ Picovoice

# settings - vosk
settings-auto-detect = Авто-определение
settings-vosk-model = Модель распознавания речи (Vosk)
settings-vosk-model-desc =
    Выберите модель Vosk для распознавания речи.
    Вы можете скачать модели здесь: https://alphacephei.com/vosk/models
settings-models-not-found = Модели не найдены
settings-models-hint = Поместите модели Vosk в папку resources/vosk

# settings - openai
settings-openai-key = Ключ OpenAI
settings-openai-not-supported = В данный момент ChatGPT не поддерживается. Он будет добавлен в ближайших обновлениях.

# COMMANDS PAGE
commands-title = Команды
commands-search = Поиск команд...
commands-count = { $count } команд
commands-confirm = Точно?
commands-hint = Нажмите ▶, чтобы выполнить команду, или скажите «Джарвис» и любую из фраз.
commands-offline = Джарвис выключен: запустите его, чтобы выполнять команды кнопкой.
commands-empty = Ничего не нашлось
commands-number = число
commands-text = текст
commands-more = ещё фразы

# ERRORS
error-generic = Произошла ошибка
error-connection = Ошибка подключения
error-not-found = Не найдено

# NOTIFICATIONS
notification-saved = Настройки сохранены!
notification-error = Ошибка
notification-assistant-started = Ассистент запущен
notification-assistant-stopped = Ассистент остановлен

# SLOTS EXTRACTION
settings-slot-engine = Извлечение параметров
settings-slot-engine-desc = Извлекает параметры из голосовых команд (напр. название города, число).
settings-gliner-model = Модель GLiNER ONNX
settings-gliner-model-desc =
    Выберите вариант модели.
    Квантизированные модели (int8, uint8) быстрее, но менее точны.
settings-gliner-models-hint = Модели GLiNER не найдены.

# ETC
search-error-not-running = Ассистент не запущен
search-error-failed = Не удалось выполнить команду
settings-no-voices = Голоса не найдены

# TELEGRAM
telegram-tab = Telegram
telegram-desc = Управление этим ПК с телефона. Бот выполняет те же команды, что и голос.
telegram-enabled = Бот включён
telegram-disabled = Бот выключен
telegram-one-bot = Сначала закройте старого Telegram-бота: с одним токеном может работать только одна программа.
telegram-token = Токен бота
telegram-token-desc = Его выдаёт @BotFather в Telegram.
telegram-token-saved = Токен сохранён. Введите новый, чтобы заменить
telegram-token-save = Сохранить токен
telegram-import = Взять из старого бота (config.json)
telegram-code = Код привязки
telegram-code-desc = Отправьте этот код своему боту в Telegram. После этого он будет слушаться только вас.
telegram-linked = Бот слушается только вас.
telegram-unlink = Отвязать телефон
telegram-state-not-running = Запустите Джарвиса: бот работает, пока он включён.
telegram-state-off = Выключен
telegram-state-connecting = Подключаюсь к Telegram...
telegram-state-online = На связи
telegram-state-conflict = Этот токен использует другая программа. Закройте старого бота.
telegram-state-invalid-token = Telegram не принимает этот токен.
telegram-error-token = Это не похоже на токен бота.
telegram-error-import = В этом файле нет токена бота.
telegram-error-save = Не удалось сохранить настройки.
telegram-panel = Панель управления на телефоне
telegram-panel-desc = Экран, мышь, клавиатура, файлы и программы прямо в Telegram. Связь идёт через интернет, через Cloudflare. Войти может только привязанный телефон.
telegram-panel-off = Запустится вместе с ботом.
telegram-panel-starting = Получаю адрес, это может занять несколько минут...
telegram-panel-online = Панель готова: кнопка рядом с полем сообщения в чате с ботом.
telegram-panel-no-cloudflared = Рядом с jarvis-app.exe нет cloudflared.exe, без него панель не выйдет в сеть.
telegram-panel-rate-limited = Cloudflare просит подождать: следующая попытка через 10 минут.
