import {
  ArrowDownToLine,
  ArrowLeftRight,
  ArrowUpFromLine,
  Info,
  LayoutDashboard,
  PanelLeftClose,
  PanelLeftOpen,
  Settings,
  Smartphone,
  Wifi,
} from "lucide-react";

export type NavPage =
  | "overview"
  | "send"
  | "receive"
  | "transfers"
  | "devices"
  | "settings"
  | "about";

interface SidebarProps {
  activePage: NavPage;
  collapsed: boolean;
  isConnected: boolean;
  isWifiDirectActive: boolean;
  connBusy: boolean;
  connError: string | null;
  activeTransferCount: number;
  connectedDeviceCount: number;
  onSelectPage: (page: NavPage) => void;
  onToggleCollapse: () => void;
  onOpenConnect: () => void;
}

const WORKSPACE_ITEMS: {
  id: NavPage;
  label: string;
  icon: typeof LayoutDashboard;
  accent: string;
}[] = [
  { id: "overview", label: "Overview", icon: LayoutDashboard, accent: "indigo" },
  { id: "send", label: "Send Files", icon: ArrowUpFromLine, accent: "sky" },
  { id: "receive", label: "Receive Files", icon: ArrowDownToLine, accent: "emerald" },
  { id: "transfers", label: "Transfers", icon: ArrowLeftRight, accent: "amber" },
  { id: "devices", label: "Devices", icon: Smartphone, accent: "pink" },
];

export function Sidebar({
  activePage,
  collapsed,
  isConnected,
  isWifiDirectActive,
  connBusy,
  connError,
  activeTransferCount,
  connectedDeviceCount,
  onSelectPage,
  onToggleCollapse,
  onOpenConnect,
}: SidebarProps) {
  let dotClass = "status-dot--idle";
  let statusSubtitle = "Ready to connect";
  if (connBusy) {
    dotClass = "status-dot--starting";
    statusSubtitle = "Starting…";
  } else if (connError && !isWifiDirectActive) {
    dotClass = "status-dot--error";
    statusSubtitle = "Connection error";
  } else if (isConnected) {
    dotClass = "status-dot--active";
    statusSubtitle = `${connectedDeviceCount} device${connectedDeviceCount === 1 ? "" : "s"} paired`;
  } else if (isWifiDirectActive) {
    dotClass = "status-dot--active";
    statusSubtitle = "Active · Waiting";
  }

  return (
    <aside className={`sidebar ${collapsed ? "sidebar--collapsed" : ""}`} aria-label="Primary">
      <div className="sidebar__top">
        <div className="brand-row">
          <div className="brand-logo" aria-hidden="true">
            <Wifi size={18} strokeWidth={2.2} />
          </div>
          {!collapsed && <span className="brand-title">RustDrop</span>}
        </div>
        <button
          type="button"
          className="icon-btn"
          onClick={onToggleCollapse}
          title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
          aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
        >
          {collapsed ? <PanelLeftOpen size={17} /> : <PanelLeftClose size={17} />}
        </button>
      </div>

      {!collapsed && <div className="nav-section-label">Workspace</div>}
      <nav className="nav-group" aria-label="Workspace navigation">
        {WORKSPACE_ITEMS.map(({ id, label, icon: Icon, accent }) => {
          const active = activePage === id;
          const badge =
            id === "transfers" && activeTransferCount > 0
              ? activeTransferCount
              : id === "devices" && connectedDeviceCount > 0
                ? connectedDeviceCount
                : 0;
          return (
            <button
              key={id}
              type="button"
              className={`nav-item nav-item--accent-${accent} ${active ? "nav-item--active" : ""}`}
              onClick={() => onSelectPage(id)}
              title={collapsed ? label : undefined}
              aria-current={active ? "page" : undefined}
            >
              <Icon
                size={18}
                strokeWidth={active ? 2.2 : 1.9}
                className={`nav-icon--${accent}`}
              />
              {!collapsed && <span className="nav-label">{label}</span>}
              {!collapsed && badge > 0 && <span className="nav-badge">{badge}</span>}
            </button>
          );
        })}
      </nav>

      <div className="sidebar__spacer" />

      <div className="sidebar__bottom">
        <button
          type="button"
          className={`nav-item nav-item--accent-violet ${activePage === "settings" ? "nav-item--active" : ""}`}
          onClick={() => onSelectPage("settings")}
          title={collapsed ? "Settings" : undefined}
          aria-current={activePage === "settings" ? "page" : undefined}
        >
          <Settings
            size={18}
            strokeWidth={activePage === "settings" ? 2.2 : 1.9}
            className="nav-icon--violet"
          />
          {!collapsed && <span className="nav-label">Settings</span>}
        </button>

        <button
          type="button"
          className={`nav-item nav-item--accent-teal ${activePage === "about" ? "nav-item--active" : ""}`}
          onClick={() => onSelectPage("about")}
          title={collapsed ? "About RustDrop" : undefined}
          aria-current={activePage === "about" ? "page" : undefined}
        >
          <Info
            size={18}
            strokeWidth={activePage === "about" ? 2.2 : 1.9}
            className="nav-icon--teal"
          />
          {!collapsed && <span className="nav-label">About RustDrop</span>}
        </button>

        <button
          type="button"
          className="conn-status-btn"
          onClick={onOpenConnect}
          title={collapsed ? `Wi-Fi Direct: ${statusSubtitle}` : "Manage Wi-Fi Direct connection"}
        >
          <span className={`status-dot ${dotClass}`} aria-hidden="true" />
          {!collapsed && (
            <span className="conn-status-text">
              <span className="conn-status-title">Wi-Fi Direct</span>
              <span className="conn-status-sub">{statusSubtitle}</span>
            </span>
          )}
        </button>
      </div>
    </aside>
  );
}
