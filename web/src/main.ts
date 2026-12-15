import './styles/tokens.css';
import { applyTheme, loadChoice, watchSystemTheme } from './lib/theme.ts';

applyTheme(loadChoice());
watchSystemTheme();
await import('./components/app-root.ts');
