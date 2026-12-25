import { describe, expect, it } from "vitest";
import {
  clamp,
  formatBytes,
  formatClock,
  formatDuration,
  formatElapsed,
  formatResolution,
  titleCase,
} from "./format";

describe("format helpers", () => {
  it("formats compact durations and long takes", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(7_400)).toBe("0:07");
    expect(formatDuration(102_000)).toBe("1:42");
    expect(formatDuration(3_729_000)).toBe("1:02:09");
    expect(formatDuration(-50)).toBe("0:00");
  });

  it("formats playback clocks with optional tenths", () => {
    expect(formatClock(0)).toBe("0:00");
    expect(formatClock(65.9)).toBe("1:05");
    expect(formatClock(65.97, true)).toBe("1:05.9");
    expect(formatClock(Number.NaN, true)).toBe("0:00.0");
  });

  it("formats the recording timer as mm:ss or h:mm:ss", () => {
    expect(formatElapsed(0)).toBe("00:00");
    expect(formatElapsed(7_900)).toBe("00:07");
    expect(formatElapsed(59_999)).toBe("00:59");
    expect(formatElapsed(3_600_000 + 61_000)).toBe("1:01:01");
  });

  it("formats bytes and resolutions for library metadata", () => {
    expect(formatBytes(0)).toBe("0 MB");
    expect(formatBytes(512 * 1024)).toBe("512 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe("2.50 GB");
    expect(formatResolution({ width: 1920, height: 1080 })).toBe("1080p");
    expect(formatResolution({ width: 1280, height: 720 })).toBe("720p");
    expect(formatResolution({ width: 800, height: 600 })).toBe("800×600");
  });

  it("clamps values and title-cases labels", () => {
    expect(clamp(12, 0, 10)).toBe(10);
    expect(clamp(-3, 0, 10)).toBe(0);
    expect(clamp(5, 0, 10)).toBe(5);
    expect(titleCase("compact")).toBe("Compact");
  });
});
