/**
 * Escapes special characters (`\`, `;`, `,`, `:`, `"`) per the standard
 * Android/ZXing Wi-Fi QR code specification.
 */
export function escapeWifiQrField(value: string): string {
  return value.replace(/([\\;,:"])/g, "\\$1");
}

/**
 * Builds a standard WPA/WPA2 Wi-Fi QR payload compatible with Android 11 camera scanners.
 */
export function buildWifiQrPayload(ssid: string, passphrase: string): string {
  const safeSsid = escapeWifiQrField(ssid);
  const safePass = escapeWifiQrField(passphrase);
  return `WIFI:T:WPA;S:${safeSsid};P:${safePass};;`;
}
