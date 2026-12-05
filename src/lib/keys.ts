const KEY_LABELS: Record<string, string> = {
  Space: "Space",
  Enter: "Enter",
  Escape: "Esc",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PgUp",
  PageDown: "PgDn",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
};

export function keyLabel(token: string): string {
  if (token === "Super" || token === "Win") return "Win";
  if (token === "Ctrl" || token === "Control") return "Ctrl";
  if (token === "Alt" || token === "Option") return "Alt";
  if (token === "Shift") return "Shift";
  if (KEY_LABELS[token]) return KEY_LABELS[token];
  if (token.startsWith("Key")) return token.slice(3);
  if (token.startsWith("Digit")) return token.slice(5);
  if (token.startsWith("Numpad")) return `Num ${token.slice(6)}`;
  return token;
}

export function hotkeyTokens(value: string | null): string[] {
  if (!value) return [];
  return value
    .split("+")
    .map((token) => token.trim())
    .filter(Boolean)
    .map(keyLabel);
}

export function hotkeyLabel(value: string | null): string {
  const tokens = hotkeyTokens(value);
  return tokens.length ? tokens.join(" + ") : "未设置";
}

/** 把键盘事件转换成 Tauri 全局快捷键字符串；纯修饰键返回 null。 */
export function eventToHotkey(event: KeyboardEvent): string | null {
  const code = event.code;
  if (
    !code ||
    ["ControlLeft", "ControlRight", "AltLeft", "AltRight", "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight"].includes(
      code,
    )
  ) {
    return null;
  }
  const tokens: string[] = [];
  if (event.ctrlKey) tokens.push("Ctrl");
  if (event.altKey) tokens.push("Alt");
  if (event.shiftKey) tokens.push("Shift");
  if (event.metaKey) tokens.push("Super");
  if (tokens.length === 0) return null;
  tokens.push(code);
  return tokens.join("+");
}
