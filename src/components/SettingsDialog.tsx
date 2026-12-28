import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Field, Select, Switch } from '@fluentui/react-components';
import { useUiStore } from '../lib/uiStore';
import { ProviderSettings } from './ProviderSettings';

export function SettingsDialog({ open, close }: { open: boolean; close: () => void }) {
  const dark = useUiStore(s => s.dark);
  const leftOpen = useUiStore(s => s.leftOpen);
  const rightOpen = useUiStore(s => s.rightOpen);
  const syncLimit = useUiStore(s => s.syncLimit);
  const setTheme = useUiStore(s => s.setTheme);
  const setLeftOpen = useUiStore(s => s.setLeftOpen);
  const setRightOpen = useUiStore(s => s.setRightOpen);
  const setSyncLimit = useUiStore(s => s.setSyncLimit);

  return <Dialog open={open} onOpenChange={(_, data) => { if (!data.open) close(); }}>
    <DialogSurface className="settings-dialog"><DialogBody>
      <DialogTitle>MailSpace settings</DialogTitle>
      <DialogContent className="settings-content">
        <section><h3>Appearance</h3>
          <Switch label="Dark theme" checked={dark} onChange={(_, data) => setTheme(data.checked)} />
          <Switch label="Show navigation" checked={leftOpen} onChange={(_, data) => setLeftOpen(data.checked)} />
          <Switch label="Show reading pane" checked={rightOpen} onChange={(_, data) => setRightOpen(data.checked)} />
        </section>
        <section><h3>Mail</h3>
          <Field label="Messages per sync" hint="Applies to the next synchronization.">
            <Select value={String(syncLimit)} onChange={event => setSyncLimit(Number(event.target.value))}>
              <option value="50">50</option><option value="100">100</option><option value="250">250</option>
            </Select>
          </Field>
          <p>IMAP settings are found from the built-in provider list and Thunderbird's provider database. Domains without compatible settings cannot be connected yet.</p>
        </section>
        <section><h3>Security</h3>
          <p>Passwords and Google refresh tokens are saved in the Windows credential store. Remote images in HTML mail are blocked.</p>
        </section>
        <ProviderSettings />
      </DialogContent>
      <DialogActions><Button appearance="primary" onClick={close}>Done</Button></DialogActions>
    </DialogBody></DialogSurface>
  </Dialog>;
}
