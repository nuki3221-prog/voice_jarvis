#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; Keys of the browser scripts "voice_film_searcher" from
; https://github.com/Vasasago/commands-for-jarvis: they pick a film on the page
; argument: number of the film, play or search
action = %1%

if (action = "play")
{
    Send, ^+!s
    Send, {Space}
    Sleep, 1000
    Send, f
}
else if (action = "search")
{
    Send, ^+!a
    Sleep, 300
    Send, ^a{Backspace}
}
else
{
    key := SubStr("dfghjkzxcvbn", action, 1)
    if (action >= 1 && key != "")
        Send, ^+!%key%
}
