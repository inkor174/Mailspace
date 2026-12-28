import ReactDOM from 'react-dom/client';
import { FluentProvider, webLightTheme, webDarkTheme } from '@fluentui/react-components';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import App from './App';
import { useUiStore } from './lib/uiStore';
import './styles.css';

const queryClient = new QueryClient({ defaultOptions: { queries: { retry: 1, refetchOnWindowFocus: false } } });
const lightTheme = { ...webLightTheme, fontFamilyBase: "'Jersey 15', sans-serif", fontFamilyMonospace: "'Jersey 15', monospace", fontFamilyNumeric: "'Jersey 15', sans-serif" };
const darkTheme = { ...webDarkTheme, fontFamilyBase: "'Jersey 15', sans-serif", fontFamilyMonospace: "'Jersey 15', monospace", fontFamilyNumeric: "'Jersey 15', sans-serif" };

function Root() {
  const dark = useUiStore(s => s.dark);
  const toggle = useUiStore(s => s.toggleTheme);
  return <FluentProvider theme={dark ? darkTheme : lightTheme} className="provider">
    <QueryClientProvider client={queryClient}><App dark={dark} toggleTheme={toggle} /></QueryClientProvider>
  </FluentProvider>;
}

ReactDOM.createRoot(document.getElementById('root')!).render(<Root />);
