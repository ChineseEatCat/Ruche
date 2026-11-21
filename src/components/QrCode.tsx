import { useEffect, useState } from "react";
import { qrCode } from "../lib/tauri";

/** QR code calculé côté Rust. Toujours noir sur blanc, avec la marge de 4 modules qu'exigent les lecteurs. */
export default function QrCode({ text, size = 180 }: { text: string; size?: number }) {
  const [qr, setQr] = useState<{ size: number; path: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!text) return setQr(null);
    let live = true;
    qrCode(text).then(
      (q) => {
        if (!live) return;
        let path = "";
        q.dark.forEach((d, i) => d && (path += `M${(i % q.size) + 4} ${Math.floor(i / q.size) + 4}h1v1h-1z`));
        setQr({ size: q.size + 8, path });
        setError(null);
      },
      (e) => live && (setQr(null), setError(String(e))),
    );
    return () => {
      live = false;
    };
  }, [text]);
  if (error) return <p className="text-[13px] text-red">{error}</p>;
  if (!qr) return null;
  return (
    <svg width={size} height={size} viewBox={`0 0 ${qr.size} ${qr.size}`} shapeRendering="crispEdges" className="rounded-[8px] flex-none">
      <rect width={qr.size} height={qr.size} fill="#fff" />
      <path d={qr.path} fill="#000" />
    </svg>
  );
}
