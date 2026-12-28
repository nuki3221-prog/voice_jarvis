#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: keys as they are said, "контрол шифт эс", "альт эф четыре". Presses them in the active window.
; A word that is not a key: nothing is pressed
said = %1%
modifiers := "", key := "", f := false
mods := {"контрол": "^", "контроль": "^", "кантрол": "^", "кантрал": "^", "контрл": "^", "ctrl": "^", "control": "^", "шифт": "+", "шифте": "+", "shift": "+", "альт": "!", "альта": "!", "alt": "!", "вин": "#", "винда": "#", "виндовс": "#", "windows": "#", "win": "#"}
keys := {"энтер": "Enter", "интер": "Enter", "enter": "Enter", "ввод": "Enter", "таб": "Tab", "tab": "Tab", "эскейп": "Esc", "искейп": "Esc", "эск": "Esc", "escape": "Esc", "esc": "Esc", "пробел": "Space", "space": "Space", "спейс": "Space", "делит": "Delete", "дел": "Delete", "delete": "Delete", "бэкспейс": "Backspace", "бекспейс": "Backspace", "backspace": "Backspace", "инсерт": "Insert", "insert": "Insert", "хоум": "Home", "home": "Home", "энд": "End", "end": "End", "вверх": "Up", "вниз": "Down", "влево": "Left", "вправо": "Right", "плюс": "NumpadAdd", "минус": "-", "равно": "=", "точка": ".", "запятая": ",", "тильда": "``"}
letters := {"эй": "a", "а": "a", "би": "b", "бэ": "b", "бе": "b", "б": "b", "си": "c", "це": "c", "цэ": "c", "ц": "c", "ди": "d", "де": "d", "дэ": "d", "д": "d", "и": "i", "е": "e", "эф": "f", "ф": "f", "джи": "g", "же": "g", "г": "g", "эйч": "h", "аш": "h", "ай": "i", "джей": "j", "йот": "j", "кей": "k", "ка": "k", "к": "k", "эл": "l", "эль": "l", "л": "l", "эм": "m", "м": "m", "эн": "n", "н": "n", "о": "o", "оу": "o", "пи": "p", "пэ": "p", "пе": "p", "п": "p", "кью": "q", "ку": "q", "ар": "r", "эр": "r", "р": "r", "эс": "s", "с": "s", "ти": "t", "тэ": "t", "те": "t", "т": "t", "ю": "u", "у": "u", "ви": "v", "вэ": "v", "ве": "v", "в": "v", "дабл": "w", "икс": "x", "х": "x", "уай": "y", "игрек": "y", "зет": "z", "зэт": "z", "з": "z"}
numbers := {"ноль": 0, "один": 1, "два": 2, "три": 3, "четыре": 4, "пять": 5, "шесть": 6, "семь": 7, "восемь": 8, "девять": 9, "десять": 10, "одиннадцать": 11, "двенадцать": 12}

Loop, Parse, said, %A_Space%+-
{
    word := A_LoopField
    if (word = "" || word = "на" || word = "клавишу" || word = "клавиши" || word = "кнопку" || word = "дабл" && key = "w")
        continue
    ; "контрол плюс эс": the plus joins them. "контрол плюс" ends with it
    if (word = "плюс" && !RegExMatch(said, "плюс$"))
        continue
    number := numbers.HasKey(word) ? numbers[word] : RegExMatch(word, "^\d{1,2}$") ? word : ""
    if (mods.HasKey(word) && key = "")
    {
        if (!InStr(modifiers, mods[word]))
            modifiers .= mods[word]
    }
    else if (key = "f" && number != "" && number >= 1 && number <= 24)
        key := "F" number
    else if (key = "w" && (word = "ю" || word = "у"))
        continue
    else if (key != "")
        Fail(said)
    else if (number != "" && number < 10)
        key := number
    else if (RegExMatch(word, "^f\d{1,2}$"))
        key := word
    else if (keys.HasKey(word))
        key := keys[word]
    else if (letters.HasKey(word))
        key := letters[word]
    else if (RegExMatch(word, "^[a-z]$"))
        key := word
    else
        Fail(said)
}
if (key = "" && modifiers = "#")
    key := "LWin", modifiers := ""
if (key = "")
    Fail(said)
send := modifiers "{" key "}"
if (DryRun("press " send))
    ExitApp
SendInput, %send%
ExitApp

Fail(said) {
    NotifyLater("Не знаю таких клавиш: " said)
    ExitApp, 2
}
