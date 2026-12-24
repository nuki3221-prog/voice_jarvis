#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; the program passes the page chosen in its settings
EnvGet, url, JARVIS_WEATHER
if (url = "")
    url = https://weather.com/
Run, %url%
