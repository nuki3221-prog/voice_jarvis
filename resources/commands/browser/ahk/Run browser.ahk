#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; path of the default browser: from its open command take the .exe
RegRead, progId, HKEY_CURRENT_USER, Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice, ProgId
RegRead, openCommand, HKEY_CLASSES_ROOT, %progId%\shell\open\command

if RegExMatch(openCommand, "Oi)^""?(.+?\.exe)", found)
    Run, % """" found.Value(1) """"
else
    Run, http://google.com
