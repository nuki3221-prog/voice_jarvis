#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: dark or light
theme = %1%
light := (theme = "light")
key := "Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
RegWrite, REG_DWORD, HKEY_CURRENT_USER, %key%, AppsUseLightTheme, %light%
RegWrite, REG_DWORD, HKEY_CURRENT_USER, %key%, SystemUsesLightTheme, %light%

; tell the running programs
setting := "ImmersiveColorSet"
DllCall("SendMessageTimeout", "Ptr", 0xFFFF, "UInt", 0x1A, "Ptr", 0, "Str", setting, "UInt", 2, "UInt", 1000, "Ptr*", result)
