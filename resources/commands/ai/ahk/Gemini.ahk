#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: the task. Opens the Gemini app and puts the task into it.
; Nothing is sent from here: the owner reads it there and presses Enter.
; The app has no links with a text, so the task goes through the clipboard and stays there:
; if the window was not ready, Ctrl+V does the rest
task = %1%
if (task = "")
    ExitApp, 1
text := Dictated(task)

app := FindApp("Gemini")
if (DryRun("gemini " app " " text))
    ExitApp
if (app = "")
{
    NotifyLater("Приложение Gemini не установлено")
    ExitApp, 2
}
; in the tray it has no window, but the page is loaded
running := IsRunning("Gemini.exe")
Clipboard := text
ClipWait, 2
; a second start only shows the window
Run, %app%,, UseErrorLevel
if (ErrorLevel)
    ExitApp, 1
WinWait, ahk_exe Gemini.exe,, 20
WinActivate, ahk_exe Gemini.exe
WinWaitActive, ahk_exe Gemini.exe,, 5
if (ErrorLevel)
{
    NotifyLater("Откройте Gemini и нажмите Ctrl+V: текст скопирован")
    ExitApp
}
; the page loads after the window
Sleep, % running ? 1000 : 6000
; only there: the owner may have gone to another window
if (WinActive("ahk_exe Gemini.exe"))
{
    SendInput, ^v
    NotifyLater("Задача в Gemini. Проверьте текст и нажмите Enter. Пусто? Нажмите Ctrl+V")
}
else
    NotifyLater("Откройте Gemini и нажмите Ctrl+V: текст скопирован")
ExitApp
