#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: the task. Opens a new chat in the ChatGPT app with the task already written.
; Nothing is sent from here: the owner reads it there and presses Enter.
; codex:// is the address of the ChatGPT app, https://learn.chatgpt.com/docs/reference/commands
task = %1%
if (task = "")
    ExitApp, 1
link := "codex://new?prompt=" Encode(Dictated(task))

if (DryRun("chatgpt " link))
    ExitApp
RegRead, handler, HKEY_CLASSES_ROOT\codex, URL Protocol
if (ErrorLevel)
{
    NotifyLater("Приложение ChatGPT не установлено")
    ExitApp, 2
}
Run, %link%,, UseErrorLevel
if (ErrorLevel)
    ExitApp, 1
NotifyLater("Задача в ChatGPT. Проверьте текст и нажмите Enter")
ExitApp
