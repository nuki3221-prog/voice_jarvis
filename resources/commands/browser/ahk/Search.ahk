#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; first argument: the beginning of the address, second: what to look for
address = %1%
query = %2%
Run, % address . Encode(query)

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
