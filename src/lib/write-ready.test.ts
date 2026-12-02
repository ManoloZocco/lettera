import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  isWriteReady,
  markWriteReadyAfterPaint,
  onWriteReady,
  resetWriteReadyForTests,
} from "./write-ready";

const afterTwoFrames = () => new Promise((resolve) => setTimeout(resolve, 60));

describe("write-ready", () => {
  beforeEach(() => resetWriteReadyForTests());

  it("is marked after the next painted frame", async () => {
    const run = vi.fn();
    onWriteReady(run);
    markWriteReadyAfterPaint();
    expect(run).not.toHaveBeenCalled();
    await afterTwoFrames();
    expect(run).toHaveBeenCalledOnce();
    expect(isWriteReady()).toBe(true);
  });

  it("a reset drops a mark still waiting for its frame", async () => {
    markWriteReadyAfterPaint();
    resetWriteReadyForTests();
    const run = vi.fn();
    onWriteReady(run);
    await afterTwoFrames();
    expect(run).not.toHaveBeenCalled();
    expect(isWriteReady()).toBe(false);
  });
});
