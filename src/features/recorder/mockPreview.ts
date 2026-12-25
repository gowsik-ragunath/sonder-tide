import type { RecordingConfig } from "@/lib/contracts";

/**
 * Browser-only preview painter. It gives `bun run dev` the same feeling as the
 * native demo source without needing Tauri or media permissions. Real builds
 * render the canvas from JPEG frames received over the local WebSocket.
 */
export function startMockPreview(
  canvas: HTMLCanvasElement,
  config: RecordingConfig,
  onFrame: () => void,
): () => void {
  const ctx = canvas.getContext("2d");
  if (!ctx) return () => undefined;

  const W = 1280;
  const H = 720;
  canvas.width = W;
  canvas.height = H;
  let raf = 0;
  let last = 0;
  let first = true;
  const started = performance.now();

  const draw = (now: number) => {
    raf = requestAnimationFrame(draw);
    if (now - last < 62) return;
    last = now;
    const t = (now - started) / 1000;

    // Backdrop gradient
    const bg = ctx.createLinearGradient(0, 0, W, H);
    bg.addColorStop(0, "#03110c");
    bg.addColorStop(0.5, "#09251c");
    bg.addColorStop(0.84, "#5a3004");
    bg.addColorStop(1, "#a55704");
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, W, H);

    // Warm glow
    const glowX = W * (0.2 + 0.08 * Math.sin(t * 0.2));
    const glowY = H * 0.25;
    const glow = ctx.createRadialGradient(glowX, glowY, 10, glowX, glowY, 480);
    glow.addColorStop(0, "rgba(243, 210, 175, 0.44)");
    glow.addColorStop(0.5, "rgba(165, 87, 4, 0.2)");
    glow.addColorStop(1, "rgba(165, 87, 4, 0)");
    ctx.fillStyle = glow;
    ctx.fillRect(0, 0, W, H);

    // Tide arcs anchored bottom-left
    const cx = W * 0.12;
    const cy = H * 0.98;
    const spacing = 78;
    for (let i = 0; i < 11; i++) {
      const r = spacing * (i + 1) - ((t * 22) % spacing);
      const alpha = Math.max(0, 0.15 * (1 - r / (H * 1.2)));
      ctx.beginPath();
      ctx.strokeStyle = i % 2 === 0 ? `rgba(248, 234, 220, ${alpha})` : `rgba(243, 210, 175, ${alpha})`;
      ctx.lineWidth = 2.2;
      ctx.arc(cx, cy, r, -Math.PI * 0.52, 0.02);
      ctx.stroke();
    }

    // Slow ribbon
    ctx.beginPath();
    for (let x = -20; x <= W + 20; x += 12) {
      const y = H * 0.84 + Math.sin(x / 150 + t * 0.5) * 22 + Math.sin(x / 61 + t * 0.8) * 6;
      if (x === -20) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = "rgba(248, 234, 220, 0.24)";
    ctx.lineWidth = 2;
    ctx.stroke();

    drawFloatingBadge(ctx, W, config);

    if (config.screenSource) {
      drawScreenCard(ctx, W, H, t, config);
      if (config.cameraSource) drawCameraPip(ctx, W, H, t, config.pipCorner);
    } else if (config.cameraSource) {
      drawCameraOnly(ctx, W, H, t);
    } else {
      ctx.fillStyle = "rgba(248, 234, 220, 0.72)";
      ctx.font = "500 30px 'Instrument Sans Variable', sans-serif";
      ctx.textAlign = "center";
      ctx.fillText("Choose a screen or camera to begin", W / 2, H / 2);
    }

    if (first) {
      first = false;
      onFrame();
    }
  };

  raf = requestAnimationFrame(draw);
  return () => cancelAnimationFrame(raf);
}

function roundRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
}

function drawFloatingBadge(
  ctx: CanvasRenderingContext2D,
  W: number,
  config: RecordingConfig,
) {
  ctx.save();
  ctx.font = "600 11px 'JetBrains Mono Variable', monospace";
  ctx.textBaseline = "middle";
  ctx.textAlign = "left";
  ctx.fillStyle = "rgba(248, 234, 220, 0.62)";
  ctx.fillText("BROWSER PREVIEW", 46, 42);
  ctx.fillStyle = "rgba(243, 210, 175, 0.46)";
  ctx.fillText(`TEST SCENE / ${config.resolution.toUpperCase()} / 30 FPS`, 46, 62);
  ctx.restore();
  void W;
}

function drawScreenCard(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  t: number,
  config: RecordingConfig,
) {
  const both = Boolean(config.cameraSource);
  const marginX = both ? 74 : 0;
  const marginY = both ? 62 : 0;
  const cw = W - marginX * 2;
  const ch = H - marginY * 2;
  const x = marginX;
  const y = marginY;
  const radius = both ? 26 : 0;

  ctx.save();
  if (both) {
    ctx.shadowColor = "rgba(1, 8, 5, 0.55)";
    ctx.shadowBlur = 48;
    ctx.shadowOffsetY = 20;
  }
  roundRect(ctx, x, y, cw, ch, radius);
  ctx.clip();

  // Mock desktop canvas
  const desk = ctx.createLinearGradient(x, y, x + cw, y + ch);
  desk.addColorStop(0, "#03110c");
  desk.addColorStop(1, "#5a3004");
  ctx.fillStyle = desk;
  ctx.fillRect(x, y, cw, ch);

  // Big sun
  const sunX = x + cw * 0.7;
  const sunY = y + ch * 0.36 + Math.sin(t * 0.35) * 5;
  const sun = ctx.createRadialGradient(sunX, sunY, 8, sunX, sunY, ch * 0.36);
  sun.addColorStop(0, "rgba(243, 210, 175, 0.96)");
  sun.addColorStop(0.42, "rgba(165, 87, 4, 0.62)");
  sun.addColorStop(1, "rgba(165, 87, 4, 0)");
  ctx.fillStyle = sun;
  ctx.beginPath();
  ctx.arc(sunX, sunY, ch * 0.36, 0, Math.PI * 2);
  ctx.fill();

  // Rolling hills / wave layers
  const layers: Array<[number, string, number, number]> = [
    [0.7, "#a55704", 22, 0.18],
    [0.77, "#7c4203", 28, 0.3],
    [0.85, "#143a2c", 34, 0.44],
    [0.93, "#03110c", 24, 0.6],
  ];
  layers.forEach(([pos, color, amp, speed], index) => {
    ctx.beginPath();
    ctx.moveTo(x, y + ch);
    for (let px = 0; px <= cw; px += 10) {
      const py =
        y + ch * pos +
        Math.sin(px / (150 + index * 26) + t * speed + index) * amp +
        Math.sin(px / 53 + t * speed * 1.7 + index * 2) * (amp * 0.25);
      ctx.lineTo(x + px, py);
    }
    ctx.lineTo(x + cw, y + ch);
    ctx.closePath();
    ctx.fillStyle = color;
    ctx.fill();
  });

  // Mock note card inside the screen
  const cardW = cw * 0.28;
  const cardH = ch * 0.46;
  const cardX = x + cw * 0.08;
  const cardY = y + ch * 0.17 + Math.sin(t * 0.4) * 6;
  ctx.shadowColor = "rgba(1, 8, 5, 0.45)";
  ctx.shadowBlur = 30;
  ctx.shadowOffsetY = 14;
  roundRect(ctx, cardX, cardY, cardW, cardH, 24);
  ctx.fillStyle = "rgba(4, 18, 13, 0.86)";
  ctx.fill();
  ctx.shadowColor = "transparent";

  ctx.fillStyle = "rgba(248, 234, 220, 0.9)";
  ctx.font = "600 24px 'Instrument Sans Variable', sans-serif";
  ctx.textAlign = "left";
  ctx.textBaseline = "alphabetic";
  ctx.fillText("Good morning.", cardX + 26, cardY + 54);
  ctx.fillStyle = "rgba(243, 210, 175, 0.6)";
  ctx.font = "400 17px 'Instrument Sans Variable', sans-serif";
  ctx.fillText("A quiet place to think out loud.", cardX + 26, cardY + 84);

  // placeholders
  [0.58, 0.68, 0.78].forEach((p, i) => {
    roundRect(ctx, cardX + 26, cardY + cardH * p, cardW * (0.68 - i * 0.1), 12, 6);
    ctx.fillStyle = `rgba(248, 234, 220, ${0.18 - i * 0.03})`;
    ctx.fill();
  });

  // Rec line in the mock card
  ctx.beginPath();
  ctx.arc(cardX + 36, cardY + cardH * 0.9, 6, 0, Math.PI * 2);
  ctx.fillStyle = "#f3d2af";
  ctx.fill();
  ctx.fillStyle = "rgba(248, 234, 220, 0.62)";
  ctx.font = "500 14px 'JetBrains Mono Variable', monospace";
  ctx.fillText("00:12", cardX + 52, cardY + cardH * 0.9 + 5);

  // Tiny stars
  for (let i = 0; i < 22; i++) {
    const sx = x + cw * (0.42 + ((i * 53) % 55) / 100);
    const sy = y + ch * (((i * 29) % 58) / 100 + 0.05);
    const a = 0.2 + 0.3 * Math.abs(Math.sin(t * (0.4 + (i % 5) * 0.1) + i));
    ctx.beginPath();
    ctx.arc(sx, sy, 1.6 + (i % 3) * 0.5, 0, Math.PI * 2);
    ctx.fillStyle = `rgba(248, 234, 220, ${a})`;
    ctx.fill();
  }

  ctx.restore();
  if (both) {
    roundRect(ctx, x + 0.5, y + 0.5, cw - 1, ch - 1, radius);
    ctx.strokeStyle = "rgba(248, 234, 220, 0.24)";
    ctx.lineWidth = 1.5;
    ctx.stroke();
  }
}

function drawCameraPip(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  t: number,
  corner: RecordingConfig["pipCorner"],
) {
  const pipW = W * 0.228;
  const pipH = pipW * (9 / 16);
  const mx = W * 0.058;
  const my = H * 0.072;
  let x = W - mx - pipW;
  let y = H - my - pipH;
  if (corner === "topLeft") {
    x = mx;
    y = my;
  } else if (corner === "topRight") {
    x = W - mx - pipW;
    y = my;
  } else if (corner === "bottomLeft") {
    x = mx;
    y = H - my - pipH;
  }

  ctx.save();
  ctx.shadowColor = "rgba(1, 8, 5, 0.55)";
  ctx.shadowBlur = 32;
  ctx.shadowOffsetY = 14;
  roundRect(ctx, x, y, pipW, pipH, pipW * 0.085);
  ctx.fillStyle = "#a55704";
  ctx.fill();
  ctx.shadowColor = "transparent";

  roundRect(ctx, x, y, pipW, pipH, pipW * 0.085);
  ctx.clip();
  const g = ctx.createLinearGradient(x, y, x + pipW, y + pipH);
  g.addColorStop(0, "#09251c");
  g.addColorStop(1, "#a55704");
  ctx.fillStyle = g;
  ctx.fillRect(x, y, pipW, pipH);

  const cx = x + pipW / 2;
  const breath = Math.sin(t * 1.4) * 3;
  // shoulders
  roundRect(ctx, cx - pipW * 0.31, y + pipH * 0.66 + breath, pipW * 0.62, pipH * 0.58, pipW * 0.24);
  ctx.fillStyle = "rgba(4, 18, 13, 0.94)";
  ctx.fill();
  // head
  ctx.beginPath();
  ctx.arc(cx, y + pipH * 0.44 + breath, pipH * 0.19, 0, Math.PI * 2);
  ctx.fillStyle = "#f3d2af";
  ctx.fill();
  // sun disc
  ctx.beginPath();
  ctx.arc(x + pipW * 0.8, y + pipH * 0.22, pipH * 0.12, 0, Math.PI * 2);
  ctx.fillStyle = "rgba(248, 234, 220, 0.85)";
  ctx.fill();
  ctx.restore();

  roundRect(ctx, x, y, pipW, pipH, pipW * 0.085);
  ctx.strokeStyle = "rgba(248, 234, 220, 0.95)";
  ctx.lineWidth = 5;
  ctx.stroke();
}

function drawCameraOnly(ctx: CanvasRenderingContext2D, W: number, H: number, t: number) {
  const g = ctx.createLinearGradient(0, 0, W, H);
  g.addColorStop(0, "#09251c");
  g.addColorStop(1, "#a55704");
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, W, H);

  const glow = ctx.createRadialGradient(W * 0.2, H * 0.25, 10, W * 0.2, H * 0.25, 520);
  glow.addColorStop(0, "rgba(243, 210, 175, 0.4)");
  glow.addColorStop(1, "rgba(243, 210, 175, 0)");
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, W, H);

  const breath = Math.sin(t * 1.4) * 10;
  roundRect(ctx, W * 0.24, H * 0.66 + breath, W * 0.52, H * 0.6, 190);
  ctx.fillStyle = "rgba(4, 18, 13, 0.94)";
  ctx.fill();
  ctx.beginPath();
  ctx.arc(W * 0.5, H * 0.42 + breath, H * 0.185, 0, Math.PI * 2);
  ctx.fillStyle = "#f3d2af";
  ctx.fill();
  ctx.beginPath();
  ctx.arc(W * 0.78, H * 0.2, H * 0.13, 0, Math.PI * 2);
  ctx.fillStyle = "rgba(248, 234, 220, 0.88)";
  ctx.fill();

  for (let i = 0; i < 9; i++) {
    const x = W * (0.12 + 0.78 * ((i * 37) % 100) / 100);
    const y = H * (0.1 + 0.54 * ((i * 61) % 100) / 100);
    ctx.beginPath();
    ctx.arc(x + Math.sin(t * 0.3 + i) * 16, y, 12 + (i % 4) * 7, 0, Math.PI * 2);
    ctx.fillStyle = "rgba(243, 210, 175, 0.16)";
    ctx.fill();
  }
}
