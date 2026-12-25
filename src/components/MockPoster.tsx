import { useMemo, type CSSProperties } from "react";
import { cn } from "@/lib/format";

/**
 * An in-app abstract "poster" for browser mock recordings. Real recordings use
 * a JPEG extracted by FFmpeg; this keeps the mock library warm and visual.
 */
export function MockPoster({
  seed,
  className,
  muted = false,
}: {
  seed: string;
  className?: string;
  muted?: boolean;
}) {
  const variant = useMemo(() => {
    let hash = 0;
    for (let i = 0; i < seed.length; i++) hash = (hash * 31 + seed.charCodeAt(i)) >>> 0;
    return (hash >>> 8) % 4;
  }, [seed]);

  // Every variant is built from the Color Hunt palette:
  // #09251C deep green, #A55704 burnt orange, #F3D2AF peach, #F8EADC cream.
  const palettes = [
    { a: "#03110C", b: "#09251C", c: "#A55704", sun: "#F3D2AF", d: "#03110C" },
    { a: "#5A2F03", b: "#A55704", c: "#D28B45", sun: "#F8EADC", d: "#09251C" },
    { a: "#03110C", b: "#0F3226", c: "#1E4C3A", sun: "#F3D2AF", d: "#09251C" },
    { a: "#3A1F03", b: "#7C4203", c: "#A55704", sun: "#F8EADC", d: "#09251C" },
  ];
  const p = palettes[variant];
  const sunX = [72, 26, 56, 34][variant];
  const sunY = [30, 34, 24, 28][variant];
  const sunR = [24, 17, 20, 18][variant];
  const style: CSSProperties = {
    background: `linear-gradient(150deg, ${p.a} 0%, ${p.b} 58%, ${p.c} 100%)`,
    filter: muted ? "saturate(0.72) brightness(0.84)" : undefined,
  };

  return (
    <div className={cn("relative h-full w-full overflow-hidden", className)} style={style} aria-hidden="true">
      <div
        className="absolute rounded-full blur-[2px]"
        style={{
          left: `${sunX}%`,
          top: `${sunY}%`,
          width: `${sunR * 2}%`,
          aspectRatio: "1",
          background: `radial-gradient(circle at 38% 35%, ${p.sun} 0%, ${p.sun}aa 45%, transparent 72%)`,
          opacity: 0.95,
        }}
      />
      <svg
        viewBox="0 0 400 225"
        className="absolute inset-0 h-full w-full"
        preserveAspectRatio="xMidYMid slice"
      >
        <defs>
          <linearGradient id={`mp-fade-${variant}`} x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#F8EADC" stopOpacity="0.42" />
            <stop offset="1" stopColor="#F3D2AF" stopOpacity="0.02" />
          </linearGradient>
        </defs>
        {[70, 110, 150, 190, 230].map((r, i) => (
          <circle
            key={r}
            cx="40"
            cy="235"
            r={r}
            fill="none"
            stroke={`url(#mp-fade-${variant})`}
            strokeWidth={i % 2 === 0 ? 1.3 : 0.9}
            opacity={1 - i * 0.16}
          />
        ))}
        <path
          d="M-20 160 C 45 130, 90 178, 150 152 S 250 120, 300 148 S 360 170, 430 144 L 430 240 L -20 240 Z"
          fill={p.d}
          opacity="0.82"
        />
        <path
          d="M-20 186 C 55 162, 105 200, 175 176 S 270 152, 330 176 S 390 196, 430 174 L 430 240 L -20 240 Z"
          fill={p.a}
          opacity="0.88"
        />
        <path
          d="M-20 205 C 50 190, 120 216, 200 198 S 300 182, 430 202"
          fill="none"
          stroke="rgba(248, 234, 220, 0.26)"
          strokeWidth="1.4"
        />
      </svg>
      <div className="absolute inset-0 bg-[radial-gradient(closest-side_at_50%_45%,transparent_50%,rgba(2,10,7,0.42))]" />
      <div
        className="pointer-events-none absolute inset-0 opacity-[0.18] mix-blend-soft-light"
        style={{
          backgroundImage:
            "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='140' height='140'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)' opacity='.8'/%3E%3C/svg%3E\")",
        }}
      />
    </div>
  );
}
