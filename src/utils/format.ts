export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

export function formatDuration(ms: number): string {
  const secs = Math.max(0, Math.floor(ms / 1000));
  if (secs < 60) return `${secs}s`;
  const mins = Math.floor(secs / 60);
  const rem = secs % 60;
  return `${mins}m ${rem}s`;
}

export function formatClock(ms: number): string {
  return new Date(ms).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatDateTime(ms: number): string {
  return new Date(ms).toLocaleString([], {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatRelativeSeconds(seconds: number): string {
  if (seconds <= 2) return "Just now";
  if (seconds < 60) return `${seconds}s ago`;
  const mins = Math.floor(seconds / 60);
  if (mins < 60) return `${mins}m ago`;
  return `${Math.floor(mins / 60)}h ago`;
}

export function formatDisplayPath(path: string | null | undefined): string {
  if (!path) return "";
  return path.replace(/^\\\\\?\\/, "");
}

export type FileCategory = "image" | "video" | "audio" | "archive" | "document" | "other";

export function classifyExtension(ext: string): FileCategory {
  const e = ext.toLowerCase();
  if (["jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "heic"].includes(e)) return "image";
  if (["mp4", "mkv", "mov", "avi", "webm", "wmv"].includes(e)) return "video";
  if (["mp3", "wav", "flac", "aac", "ogg", "m4a"].includes(e)) return "audio";
  if (["zip", "rar", "7z", "tar", "gz", "bz2"].includes(e)) return "archive";
  if (["pdf", "doc", "docx", "txt", "md", "xls", "xlsx", "ppt", "pptx", "csv"].includes(e)) {
    return "document";
  }
  return "other";
}
