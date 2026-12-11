export type Lang = "auto" | "zh-CN" | "en";
export type ResolvedLang = "zh-CN" | "en";
export type Translator = (key: string, params?: Record<string, string | number>) => string;

const zh: Record<string, string> = {
  appTitle: "OpenWrt 管理中心",
  settings: "设置",
  addDevice: "添加设备",
  editDevice: "编辑设备",
  close: "关闭",
  closeHint: "关闭提示",

  programName: "程序名",
  version: "版本",
  showDisabled: "显示未启用",
  showUnconnected: "显示未连接",
  multiWindow: "多窗口模式",
  language: "语言",
  langAuto: "自动（跟随系统）",
  langZh: "简体中文",
  langEn: "English",

  errorLoad: "加载设备列表失败：{msg}",
  errorSave: "保存设备失败：{msg}",
  errorDelete: "删除设备失败：{msg}",
  errorOpen: "打开 LuCI 失败：{msg}",
  errorEnable: "启用设备失败：{msg}",
  errorReboot: "重启失败：{msg}",
  errorReorder: "保存设备顺序失败：{msg}",
  noticeEnabled: "已启用「{name}」，正在检测状态…",
  noticeReboot: "已向「{name}」发送重启指令，设备会断开约 1–2 分钟，之后可再刷新状态。",

  loading: "正在加载设备列表…",
  emptyTitle: "还没有设备",
  emptyDesc: "添加你的第一台 OpenWrt 设备，保存地址和登录信息后即可快速访问。",

  deviceNotEnabled: "设备未启用",
  openDevice: "打开 {name} 的 LuCI",
  openAddress: "打开 {host} 的 LuCI",
  expandActions: "展开操作",
  collapseActions: "收起操作",
  manualLogin: "手动登录",
  statusOnline: "在线",
  statusOffline: "离线",
  statusChecking: "检测中",
  notEnabled: "未启用",
  unreachable: "无法连接",
  noInfo: "暂无系统信息",
  infoModel: "型号",
  infoRelease: "版本",
  infoUptime: "运行",
  infoMemory: "内存",

  enable: "启用",
  rebooting: "重启中…",
  reboot: "重启",
  edit: "编辑",
  delete: "删除",

  footerPrefix: "共 {count} 台设备",
  footerOnline: "{count}台在线",
  footerChecking: "检测中…",
  hiddenSuffix: "（已隐藏 {count} 台）",
  allHidden: "所有设备都已隐藏，可在设置里调整「显示未启用」「显示未连接」。",
  checkingStatus: "正在检测状态…",
  refreshStatus: "刷新",

  rebootTitle: "重启设备",
  rebootDesc: "确定要重启「{name}」吗？设备会立即断开连接，大约 1–2 分钟后才能重新访问。",
  rebootNow: "立即重启",
  deleteTitle: "删除设备",
  deleteDesc: "确定要删除「{name}」吗？此操作无法撤销。",
  cancel: "取消",

  deviceName: "设备名称",
  namePlaceholder: "例如：客厅路由器",
  protocol: "协议",
  address: "IP 地址 / 主机名",
  addressPlaceholder: "例如：192.168.1.1",
  port: "端口",
  username: "用户名",
  password: "密码",
  passwordPlaceholder: "LuCI 登录密码",
  showPassword: "显示密码",
  hidePassword: "隐藏密码",
  show: "显示",
  hide: "隐藏",
  authMode: "登录方式",
  authLuci: "自动登录 LuCI（推荐）",
  authManual: "手动登录（页面内输入）",
  authHint: "自动登录会在 LuCI 登录页自动填入上方账号密码并提交；若设备使用其他认证方式请选择手动登录。",
  enabled: "启用",
  saveChanges: "保存",
};

const en: Record<string, string> = {
  appTitle: "OpenWrt LuCI Hub",
  settings: "Settings",
  addDevice: "Add device",
  editDevice: "Edit device",
  close: "Close",
  closeHint: "Dismiss",

  programName: "App",
  version: "Version",
  showDisabled: "Show disabled",
  showUnconnected: "Show unconnected",
  multiWindow: "Multi-window mode",
  language: "Language",
  langAuto: "Auto (follow system)",
  langZh: "简体中文",
  langEn: "English",

  errorLoad: "Failed to load devices: {msg}",
  errorSave: "Failed to save device: {msg}",
  errorDelete: "Failed to delete device: {msg}",
  errorOpen: "Failed to open LuCI: {msg}",
  errorEnable: "Failed to enable device: {msg}",
  errorReboot: "Failed to reboot: {msg}",
  errorReorder: "Failed to save device order: {msg}",
  noticeEnabled: "Enabled \"{name}\", checking status…",
  noticeReboot: "Reboot command sent to \"{name}\". It will be offline for about 1–2 minutes; refresh the status afterwards.",

  loading: "Loading devices…",
  emptyTitle: "No devices yet",
  emptyDesc: "Add your first OpenWrt device — save its address and credentials for quick access.",

  deviceNotEnabled: "Device disabled",
  openDevice: "Open LuCI for {name}",
  openAddress: "Open LuCI for {host}",
  expandActions: "Show actions",
  collapseActions: "Hide actions",
  manualLogin: "Manual login",
  statusOnline: "Online",
  statusOffline: "Offline",
  statusChecking: "Checking",
  notEnabled: "Disabled",
  unreachable: "Unreachable",
  noInfo: "No system info yet",
  infoModel: "Model",
  infoRelease: "Release",
  infoUptime: "Uptime",
  infoMemory: "Memory",

  enable: "Enable",
  rebooting: "Rebooting…",
  reboot: "Reboot",
  edit: "Edit",
  delete: "Delete",

  footerPrefix: "{count} devices",
  footerOnline: "{count} online",
  footerChecking: "Checking…",
  hiddenSuffix: "({count} hidden)",
  allHidden: "All devices are hidden. Adjust \"Show disabled\" / \"Show unconnected\" in Settings.",
  checkingStatus: "Checking status…",
  refreshStatus: "Refresh",

  rebootTitle: "Reboot device",
  rebootDesc: "Reboot \"{name}\"? It will disconnect immediately and be available again in about 1–2 minutes.",
  rebootNow: "Reboot now",
  deleteTitle: "Delete device",
  deleteDesc: "Delete \"{name}\"? This cannot be undone.",
  cancel: "Cancel",

  deviceName: "Device name",
  namePlaceholder: "e.g. Living room router",
  protocol: "Protocol",
  address: "IP address / hostname",
  addressPlaceholder: "e.g. 192.168.1.1",
  port: "Port",
  username: "Username",
  password: "Password",
  passwordPlaceholder: "LuCI password",
  showPassword: "Show password",
  hidePassword: "Hide password",
  show: "Show",
  hide: "Hide",
  authMode: "Login mode",
  authLuci: "Auto login to LuCI (recommended)",
  authManual: "Manual login (enter on page)",
  authHint: "Auto login fills in the credentials above and submits the LuCI login form. Choose manual login if the device uses another auth method.",
  enabled: "Enabled",
  saveChanges: "Save",
};

export function resolveLang(pref: Lang): ResolvedLang {
  if (pref === "zh-CN" || pref === "en") return pref;
  const system = typeof navigator !== "undefined" ? navigator.language : "";
  return system.toLowerCase().startsWith("zh") ? "zh-CN" : "en";
}

export function translator(lang: ResolvedLang): Translator {
  const dict = lang === "zh-CN" ? zh : en;
  return (key, params) => {
    let text = dict[key] ?? zh[key] ?? key;
    if (params) {
      for (const [name, value] of Object.entries(params)) {
        text = text.split(`{${name}}`).join(String(value));
      }
    }
    return text;
  };
}
