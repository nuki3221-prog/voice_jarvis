#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: the task. Opens a new Claude Code session in the Claude app with the task already written.
; Nothing is sent from here: the owner reads it there and presses Enter.
; JARVIS_CLAUDE_FOLDER: the project to work in, from the settings of the main program
task = %1%
if (task = "")
    ExitApp, 1
EnvGet, folder, JARVIS_CLAUDE_FOLDER

StringUpper, first, % SubStr(task, 1, 1)
text := first SubStr(task, 2) "`n`n(Задача надиктована голосом через Jarvis, отдельные слова могли распознаться с ошибками.)"
link := "claude://code/new?q=" Encode(text)
if (folder != "" && InStr(FileExist(folder), "D"))
    link .= "&folder=" Encode(folder)

if (DryRun("claude " link))
    ExitApp
RegRead, handler, HKEY_CLASSES_ROOT\claude, URL Protocol
if (ErrorLevel)
{
    NotifyLater("Приложение Claude не установлено")
    ExitApp, 2
}
Run, %link%,, UseErrorLevel
if (ErrorLevel)
    ExitApp, 1
NotifyLater("Задача в Claude. Проверьте текст и нажмите Enter")
ExitApp

Encode(text) {
    size := StrPut(text, "UTF-8")
    VarSetCapacity(bytes, size)
    StrPut(text, &bytes, "UTF-8")
    result := ""
    Loop, % size - 1
    {
        code := NumGet(bytes, A_Index - 1, "UChar")
        if (code >= 0x30 && code <= 0x39 || code >= 0x61 && code <= 0x7A || code >= 0x41 && code <= 0x5A)
            result .= Chr(code)
        else
            result .= Format("%{:02X}", code)
    }
    return result
}
