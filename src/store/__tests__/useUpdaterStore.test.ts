import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useUpdaterStore } from '../useUpdaterStore';

describe('useUpdaterStore state machine', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useUpdaterStore.setState({
      status: 'idle',
      currentVersion: '1.0.0',
      availableUpdate: null,
      progress: { downloadedBytes: 0, totalBytes: null, percent: 0, speedBytesPerSec: 0 },
      errorMessage: null,
      autoCheckEnabled: true,
      skippedVersion: null,
      lastCheckedAt: null,
      modalOpen: false,
      bannerDismissed: false,
    });
  });

  it('triggers simulated update, skips version, and restores skipped version', () => {
    const store = useUpdaterStore.getState();
    store.triggerSimulatedUpdate();

    let s = useUpdaterStore.getState();
    expect(s.status).toBe('available');
    expect(s.availableUpdate?.version).toBe('1.1.0');
    expect(s.availableUpdate?.isSimulated).toBe(true);
    expect(s.bannerDismissed).toBe(false);

    s.skipCurrentUpdate();
    s = useUpdaterStore.getState();
    expect(s.skippedVersion).toBe('1.1.0');
    expect(s.bannerDismissed).toBe(true);
    expect(s.status).toBe('idle');

    s.clearSkippedVersion();
    expect(useUpdaterStore.getState().skippedVersion).toBeNull();
  });

  it('hydrates updater settings from persisted JSON map', () => {
    useUpdaterStore.getState().hydrateUpdaterSettings({
      autoCheckUpdates: 'false',
      skippedUpdateVersion: '"1.0.5"',
      lastUpdateCheckAt: '1700000000000',
    });

    const s = useUpdaterStore.getState();
    expect(s.autoCheckEnabled).toBe(false);
    expect(s.skippedVersion).toBe('1.0.5');
    expect(s.lastCheckedAt).toBe(1700000000000);
  });

  it('handles non-Tauri web preview check gracefully', async () => {
    await useUpdaterStore.getState().checkForUpdates({ silent: true });
    const s = useUpdaterStore.getState();
    expect(s.status).toBe('up_to_date');
    expect(s.lastCheckedAt).not.toBeNull();
  });
});
