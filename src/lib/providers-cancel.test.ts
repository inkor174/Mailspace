import { afterEach, describe, expect, it, vi } from 'vitest';
import { lookupProvider } from './providers';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

afterEach(() => { vi.unstubAllGlobals(); invoke.mockReset(); });

describe('desktop discovery cancellation', () => {
  it('cancels the native lookup and discards its late result', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    let finish!: (value: null) => void;
    invoke.mockImplementation((command: string) => command === 'discover_provider'
      ? new Promise(resolve => { finish = resolve; }) : Promise.resolve());
    const controller = new AbortController();
    const task = lookupProvider('a@cancel-check.example', controller.signal);
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('discover_provider', expect.objectContaining({ email: 'a@cancel-check.example' })));
    controller.abort();
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('cancel_discovery', expect.objectContaining({ requestId: expect.any(String) })));
    finish(null);
    await expect(task).rejects.toMatchObject({ name: 'AbortError' });
  });
});
