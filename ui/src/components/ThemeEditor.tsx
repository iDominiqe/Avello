// ============================================================================
// Theme Editor Component — VisionOS Spatial Studio
// Designed with frosted glass controls, glowing accent orbs, density & radius
// sliders with live ticks, and a real-time mini workspace preview.
// ============================================================================

import React, { useState } from 'react';
import {
  Palette,
  Image,
  Check,
  X,
  Download,
  Upload,
  Plus,
  Sparkles,
  Link,
} from 'lucide-react';
import clsx from 'clsx';
import {
  DEFAULT_ACCENT_COLORS,
  PRESET_BACKGROUNDS,
  READY_THEMES,
  ReadyThemePreset,
} from '../types/browser';

interface CustomTheme {
  id: string;
  name: string;
  accent_hex: string;
  bg_primary: string;
  bg_secondary: string;
  bg_tertiary: string;
  text_primary: string;
  text_secondary: string;
  text_muted: string;
  border_color: string;
  background_image?: string;
  background_opacity: number;
  background_blur: number;
}

interface ThemeConfig {
  mode: 'light' | 'dark' | 'amoled' | 'translucent' | 'system' | 'custom';
  accent_hex: string;
  border_radius_px: number;
  ui_scale: number;
  font_family: string;
  font_size_base: number;
  custom_css: Record<string, string>;
  animations: boolean;
  reduced_motion: boolean;
  custom_theme?: CustomTheme;
  background_image?: string;
  background_opacity: number;
  background_blur: number;
  glass_enabled?: boolean;
  glass_style?: 'frosted' | 'clear' | 'blur';
  glass_opacity?: number;
  glass_blur?: number;
  glow_enabled?: boolean;
  glow_intensity?: number;
  loading_style?: string;
  page_transition_zoom?: boolean;
  density?: 'relaxed' | 'standard' | 'tight';
  bold_focus_rings?: boolean;
  compact_sidebar_icons?: boolean;
  show_grid_lines?: boolean;
}

interface ThemeEditorProps {
  config: ThemeConfig;
  onUpdateConfig: (key: string, value: any) => void;
  onNotify?: (message: string) => void;
}

const MODE_PILLS = [
  { id: 'system', label: 'Авто' },
  { id: 'light', label: 'Светлая' },
  { id: 'dark', label: 'Тёмная' },
  { id: 'custom', label: 'Vision' },
  { id: 'amoled', label: 'AMOLED' },
] as const;

const DENSITY_STEPS: Array<{ value: 'relaxed' | 'standard' | 'tight'; label: string; idx: number }> = [
  { value: 'relaxed', label: 'Relaxed', idx: 0 },
  { value: 'standard', label: 'Standard', idx: 1 },
  { value: 'tight', label: 'Tight', idx: 2 },
];

const RADIUS_TICKS = [4, 8, 12, 16, 20];

export const ThemeEditor: React.FC<ThemeEditorProps> = ({
  config,
  onUpdateConfig,
  onNotify,
}) => {
  const [bgUrlInput, setBgUrlInput] = useState(
    config.background_image && config.background_image.startsWith('http')
      ? config.background_image
      : ''
  );

  const emitUpdate = (key: string, value: any, notice = 'Тема обновлена') => {
    onUpdateConfig(key, value);
    onNotify?.(notice);
  };

  const applyReadyTheme = (preset: ReadyThemePreset) => {
    onUpdateConfig('theme.mode', preset.mode);
    onUpdateConfig('theme.accent_hex', preset.accent_hex);
    onUpdateConfig('theme.background_image', preset.background_image || null);
    onUpdateConfig('theme.background_opacity', preset.background_opacity);
    onUpdateConfig('theme.background_blur', preset.background_blur);
    if (preset.custom_theme) {
      onUpdateConfig('theme.custom_theme', preset.custom_theme);
    }
    if (preset.tab_position) {
      onUpdateConfig('layout.tab_position', preset.tab_position);
    }
    if (preset.glass_enabled !== undefined) {
      onUpdateConfig('theme.glass_enabled', preset.glass_enabled);
    }
    if (preset.glass_style) {
      onUpdateConfig('theme.glass_style', preset.glass_style);
    }
    if (preset.glass_opacity !== undefined) {
      onUpdateConfig('theme.glass_opacity', preset.glass_opacity);
    }
    if (preset.glass_blur !== undefined) {
      onUpdateConfig('theme.glass_blur', preset.glass_blur);
    }
    if (preset.glow_enabled !== undefined) {
      onUpdateConfig('theme.glow_enabled', preset.glow_enabled);
    }
    if (preset.glow_intensity !== undefined) {
      onUpdateConfig('theme.glow_intensity', preset.glow_intensity);
    }
    onNotify?.(`Применена тема «${preset.name}»`);
  };

  const handleAccentChange = (color: string) => {
    onUpdateConfig('theme.accent_hex', color);
    if (config.mode === 'custom' && config.custom_theme) {
      onUpdateConfig('theme.custom_theme', {
        ...config.custom_theme,
        accent_hex: color,
      });
    }
    onNotify?.('Акцент обновлён');
  };

  const handleCustomColorChange = (key: keyof CustomTheme, value: string) => {
    const customTheme = config.custom_theme || {
      id: 'custom',
      name: 'Custom Theme',
      accent_hex: config.accent_hex,
      bg_primary: '#0b0f17',
      bg_secondary: '#121723',
      bg_tertiary: '#1c2334',
      text_primary: '#f8fafc',
      text_secondary: '#e2e8f0',
      text_muted: '#94a3b8',
      border_color: '#313752',
      background_opacity: 0.68,
      background_blur: 10,
    };
    onUpdateConfig('theme.custom_theme', { ...customTheme, [key]: value });
  };

  const exportTheme = () => {
    const theme = {
      mode: config.mode,
      accent_hex: config.accent_hex,
      border_radius_px: config.border_radius_px,
      ui_scale: config.ui_scale,
      font_family: config.font_family,
      font_size_base: config.font_size_base,
      density: config.density || 'standard',
      custom_theme: config.custom_theme,
      background_image: config.background_image,
      background_opacity: config.background_opacity,
      background_blur: config.background_blur,
      glass_enabled: config.glass_enabled,
      glass_style: config.glass_style,
      glass_opacity: config.glass_opacity,
      glass_blur: config.glass_blur,
    };
    const blob = new Blob([JSON.stringify(theme, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `avello-theme-${Date.now()}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const importTheme = (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = (e) => {
      try {
        const theme = JSON.parse(e.target?.result as string);
        Object.entries(theme).forEach(([k, v]) => {
          if (v !== undefined) onUpdateConfig(`theme.${k}`, v);
        });
        onNotify?.('Тема импортирована');
      } catch (err) {
        console.error('Failed to import theme:', err);
      }
    };
    reader.readAsText(file);
  };

  const currentDensity = config.density || 'standard';
  const densityIdx = DENSITY_STEPS.find(d => d.value === currentDensity)?.idx ?? 1;
  const activeColorMeta = DEFAULT_ACCENT_COLORS.find(
    c => c.value.toLowerCase() === config.accent_hex.toLowerCase()
  );
  const currentRadius = config.border_radius_px ?? 12;
  const radiusPercent = Math.min(100, Math.max(0, ((currentRadius - 4) / (20 - 4)) * 100));

  return (
    <div className="theme-editor vision-panel-flow">
      {/* Hero Title + Export/Import */}
      <div className="vision-section-hero">
        <div>
          <h3 className="vision-hero-title">Темы и VisionOS</h3>
          <p className="vision-hero-subtitle">
            Настройте визуальный стиль, глубину стекла и цвет акцента вашего рабочего пространства.
          </p>
        </div>
        <div className="vision-hero-actions">
          <button type="button" className="vision-pill-btn" onClick={exportTheme} title="Экспорт темы">
            <Download className="w-4 h-4" />
            <span>Экспорт</span>
          </button>
          <label className="vision-pill-btn" title="Импорт темы">
            <Upload className="w-4 h-4" />
            <span>Импорт</span>
            <input type="file" accept=".json" onChange={importTheme} style={{ display: 'none' }} />
          </label>
        </div>
      </div>

      {/* Main VisionOS Studio Split: Controls Left + Live Mini Workspace Preview Right */}
      <div className="vision-theme-studio-grid">
        <div className="vision-theme-controls-col">
          {/* Segmented Mode Pill */}
          <div className="vision-mode-pills-track" role="radiogroup" aria-label="Theme mode">
            {MODE_PILLS.map(m => (
              <button
                key={m.id}
                type="button"
                className={clsx('vision-mode-pill', config.mode === m.id && 'active')}
                onClick={() => emitUpdate('theme.mode', m.id)}
              >
                {m.label}
              </button>
            ))}
          </div>

          {/* Glowing Accent Orbs */}
          <div className="vision-control-block">
            <div className="vision-control-label">Акцентный цвет</div>
            <div className="vision-accent-orbs-row">
              {DEFAULT_ACCENT_COLORS.map(color => {
                const isSelected = color.value.toLowerCase() === config.accent_hex.toLowerCase();
                return (
                  <div key={color.value} className="vision-orb-wrap">
                    <button
                      type="button"
                      className={clsx('vision-accent-orb', isSelected && 'active')}
                      style={
                        {
                          '--orb-color': color.value,
                          background: `radial-gradient(circle at 32% 30%, color-mix(in srgb, ${color.value} 65%, #ffffff), ${color.value} 70%)`,
                        } as React.CSSProperties
                      }
                      onClick={() => handleAccentChange(color.value)}
                      title={color.name}
                    >
                      {isSelected && <span className="vision-orb-inner-ring" />}
                    </button>
                    {isSelected && <span className="vision-orb-caption">{color.name}</span>}
                  </div>
                );
              })}

              <div className="vision-orb-wrap">
                <label
                  className={clsx('vision-accent-orb is-picker', !activeColorMeta && 'active')}
                  style={{
                    '--orb-color': config.accent_hex,
                    background: `conic-gradient(from 0deg, #ef4444, #eab308, #22c55e, #06b6d4, #8b5cf6, #ec4899, #ef4444)`,
                  } as React.CSSProperties}
                  title="Выбрать произвольный цвет"
                >
                  <input
                    type="color"
                    value={config.accent_hex}
                    onChange={e => handleAccentChange(e.target.value)}
                    style={{ opacity: 0, width: '100%', height: '100%', cursor: 'pointer' }}
                  />
                </label>
                {!activeColorMeta && <span className="vision-orb-caption">{config.accent_hex}</span>}
              </div>
            </div>
          </div>

          {/* Density Slider */}
          <div className="vision-control-block">
            <div className="vision-control-head">
              <span className="vision-control-label">Плотность (Density)</span>
              <span className="vision-control-value">{DENSITY_STEPS[densityIdx]?.label}</span>
            </div>
            <div className="vision-slider-shell">
              <div className="vision-slider-track-bg">
                <div
                  className="vision-slider-track-fill"
                  style={{ width: `${(densityIdx / 2) * 100}%` }}
                />
              </div>
              <input
                type="range"
                min={0}
                max={2}
                step={1}
                value={densityIdx}
                onChange={e => {
                  const next = DENSITY_STEPS[parseInt(e.target.value, 10)]?.value || 'standard';
                  emitUpdate('theme.density', next, 'Плотность обновлена');
                }}
                className="vision-range-input"
              />
            </div>
            <div className="vision-slider-ticks">
              {DENSITY_STEPS.map(step => (
                <button
                  key={step.value}
                  type="button"
                  className={clsx('vision-tick-label', currentDensity === step.value && 'active')}
                  onClick={() => emitUpdate('theme.density', step.value, 'Плотность обновлена')}
                >
                  {step.label}
                </button>
              ))}
            </div>
          </div>

          {/* Font Family Glass Dropdown */}
          <div className="vision-control-block">
            <div className="vision-control-head">
              <span className="vision-control-label">Шрифт интерфейса</span>
              <span className="vision-control-value">{config.font_size_base}px</span>
            </div>
            <div className="vision-font-row">
              <select
                value={config.font_family}
                onChange={e => emitUpdate('theme.font_family', e.target.value, 'Шрифт обновлён')}
                className="vision-glass-select"
              >
                <option value="system-ui, -apple-system, BlinkMacSystemFont, 'SF Pro Display', 'Segoe UI', Roboto, sans-serif">
                  SF Pro / System Glass
                </option>
                <option value="'Inter', system-ui, sans-serif">Inter</option>
                <option value="'Segoe UI Variable', 'Segoe UI', sans-serif">Segoe UI Variable</option>
                <option value="'Roboto', sans-serif">Roboto</option>
                <option value="'Montserrat', sans-serif">Montserrat</option>
                <option value="'Poppins', sans-serif">Poppins</option>
                <option value="'Nunito', sans-serif">Nunito</option>
              </select>
            </div>
          </div>

          {/* Corner Radius Slider */}
          <div className="vision-control-block">
            <div className="vision-control-head">
              <span className="vision-control-label">Скругление углов (Corner radius)</span>
              <span className="vision-control-value">{currentRadius}px</span>
            </div>
            <div className="vision-slider-shell">
              <div className="vision-slider-track-bg">
                <div
                  className="vision-slider-track-fill"
                  style={{ width: `${radiusPercent}%` }}
                />
              </div>
              <input
                type="range"
                min={4}
                max={20}
                step={2}
                value={Math.min(20, Math.max(4, currentRadius))}
                onChange={e =>
                  emitUpdate('theme.border_radius_px', parseInt(e.target.value, 10), 'Скругление обновлено')
                }
                className="vision-range-input"
              />
            </div>
            <div className="vision-slider-ticks">
              {RADIUS_TICKS.map(r => (
                <button
                  key={r}
                  type="button"
                  className={clsx('vision-tick-label', currentRadius === r && 'active')}
                  onClick={() => emitUpdate('theme.border_radius_px', r, 'Скругление обновлено')}
                >
                  {r}
                </button>
              ))}
            </div>
          </div>

          {/* Signature VisionOS Toggle Rows */}
          <div className="vision-toggles-stack">
            <div className="vision-toggle-row">
              <div>
                <div className="vision-toggle-title">Плавные анимации</div>
                <div className="vision-toggle-desc">Spring-переходы вкладок, док-панели и элементов интерфейса</div>
              </div>
              <label className="vision-switch">
                <input
                  type="checkbox"
                  checked={config.animations}
                  onChange={e => emitUpdate('theme.animations', e.target.checked)}
                />
                <span className="vision-switch-track" />
              </label>
            </div>

            <div className="vision-toggle-row">
              <div>
                <div className="vision-toggle-title">Яркие кольца фокуса</div>
                <div className="vision-toggle-desc">Подчёркивать активный слой и поля ввода цветным контуром</div>
              </div>
              <label className="vision-switch">
                <input
                  type="checkbox"
                  checked={config.bold_focus_rings ?? false}
                  onChange={e => emitUpdate('theme.bold_focus_rings', e.target.checked)}
                />
                <span className="vision-switch-track" />
              </label>
            </div>

            <div className="vision-toggle-row">
              <div>
                <div className="vision-toggle-title">Пространственная сетка</div>
                <div className="vision-toggle-desc">Тонкие направляющие линии на новой вкладке и в студии</div>
              </div>
              <label className="vision-switch">
                <input
                  type="checkbox"
                  checked={config.show_grid_lines ?? true}
                  onChange={e => emitUpdate('theme.show_grid_lines', e.target.checked)}
                />
                <span className="vision-switch-track" />
              </label>
            </div>

            <div className="vision-toggle-row">
              <div>
                <div className="vision-toggle-title">Компактные иконки боковой панели</div>
                <div className="vision-toggle-desc">Освобождает максимум места для веб-страницы</div>
              </div>
              <label className="vision-switch">
                <input
                  type="checkbox"
                  checked={config.compact_sidebar_icons ?? false}
                  onChange={e => emitUpdate('theme.compact_sidebar_icons', e.target.checked)}
                />
                <span className="vision-switch-track" />
              </label>
            </div>
          </div>
        </div>

        {/* Right Live Workspace Mini-Preview (inspired by reference image) */}
        <div
          className={clsx(
            'vision-live-preview-stage',
            (config.show_grid_lines ?? true) && 'has-grid'
          )}
          style={
            {
              '--preview-radius': `${currentRadius}px`,
              '--preview-accent': config.accent_hex,
            } as React.CSSProperties
          }
        >
          <div className="vision-preview-topbar">
            <div className="vision-preview-search">Поиск вкладок, закладок, команд...</div>
            <span className="vision-preview-cta">+ Вкладка</span>
            <span className="vision-preview-chip">{DENSITY_STEPS[densityIdx]?.label}</span>
          </div>

          <div className="vision-preview-body">
            <div className={clsx('vision-preview-rail', config.compact_sidebar_icons && 'is-compact')}>
              <span className="is-active" />
              <span />
              <span />
              <span />
              <span />
            </div>

            <div className="vision-preview-canvas">
              <div className="vision-preview-cards">
                <div className="vision-preview-tile is-hero" />
                <div className="vision-preview-tile" />
                <div className="vision-preview-tile" />
                <div className="vision-preview-tile" />
                <div className="vision-preview-tile" />
                <div className="vision-preview-tile" />
              </div>

              <div className="vision-preview-timeline">
                <div className="vision-preview-timeline-bar" />
              </div>
            </div>
          </div>

          <div className="vision-preview-toast">
            <span className="vision-preview-toast-dot" />
            <span>Тема активна • {config.glass_style || 'frosted'}</span>
          </div>
        </div>
      </div>

      {/* Glassmorphism Material & Ambient Glow */}
      <div className="vision-glass-card">
        <h4 className="vision-card-title">
          <Sparkles className="w-4 h-4 text-accent" />
          Материал стекла и свечение (VisionOS Glass)
        </h4>
        <div className="settings-row" style={{ marginTop: 10 }}>
          <div className="settings-row-label">
            <span className="settings-row-title">Эффект пространственного стекла</span>
            <span className="settings-row-description">Размытие фона, глянцевые грани и глубина во всех панелях Avello</span>
          </div>
          <label className="vision-switch">
            <input
              type="checkbox"
              checked={config.glass_enabled ?? true}
              onChange={e => emitUpdate('theme.glass_enabled', e.target.checked)}
            />
            <span className="vision-switch-track" />
          </label>
        </div>

        {(config.glass_enabled ?? true) && (
          <>
            <div className="glass-material-grid" style={{ marginTop: 12 }}>
              {[
                { id: 'frosted' as const, name: 'Frosted', tag: 'visionOS', desc: 'Атласное стекло с мягким бликом', icon: 'fa-solid fa-snowflake' },
                { id: 'clear' as const, name: 'Clear', tag: 'iOS Liquid', desc: 'Жидкое стекло и яркая рефракция', icon: 'fa-solid fa-droplet' },
                { id: 'blur' as const, name: 'Blur', tag: 'Deep Matte', desc: 'Глубокая дымка и высокий контраст', icon: 'fa-solid fa-circle-half-stroke' },
              ].map(mat => {
                const active = (config.glass_style || 'frosted') === mat.id;
                return (
                  <button
                    key={mat.id}
                    type="button"
                    className={clsx('glass-material-card', `mat-${mat.id}`, active && 'active')}
                    onClick={() => emitUpdate('theme.glass_style', mat.id)}
                  >
                    <div className="glass-material-swatch">
                      <i className={mat.icon} />
                    </div>
                    <div className="glass-material-meta">
                      <div className="glass-material-head">
                        <span className="glass-material-name">{mat.name}</span>
                        <span className="glass-material-tag">{mat.tag}</span>
                      </div>
                      <span className="glass-material-desc">{mat.desc}</span>
                    </div>
                  </button>
                );
              })}
            </div>
            <div className="background-controls" style={{ marginTop: 14 }}>
              <div className="background-control">
                <label>Непрозрачность: {Math.round((config.glass_opacity ?? 0.65) * 100)}%</label>
                <input
                  type="range"
                  min="0.4"
                  max="0.96"
                  step="0.02"
                  value={config.glass_opacity ?? 0.65}
                  onChange={e => onUpdateConfig('theme.glass_opacity', parseFloat(e.target.value))}
                  className="slider"
                />
              </div>
              <div className="background-control">
                <label>Размытие (Blur): {config.glass_blur ?? 24}px</label>
                <input
                  type="range"
                  min="0"
                  max="32"
                  step="1"
                  value={config.glass_blur ?? 24}
                  onChange={e => onUpdateConfig('theme.glass_blur', parseInt(e.target.value, 10))}
                  className="slider"
                />
              </div>
              <div className="background-control">
                <label>Сила свечения: {Math.round((config.glow_intensity ?? 0.72) * 100)}%</label>
                <input
                  type="range"
                  min="0"
                  max="1"
                  step="0.05"
                  value={config.glow_intensity ?? 0.72}
                  onChange={e => onUpdateConfig('theme.glow_intensity', parseFloat(e.target.value))}
                  className="slider"
                />
              </div>
              <div className="background-control">
                <label>Масштаб UI: {Math.round(config.ui_scale * 100)}%</label>
                <input
                  type="range"
                  min="0.85"
                  max="1.35"
                  step="0.05"
                  value={config.ui_scale}
                  onChange={e => onUpdateConfig('theme.ui_scale', parseFloat(e.target.value))}
                  className="slider"
                />
              </div>
            </div>
          </>
        )}
      </div>

      {/* Ready 1-Click Themes */}
      <div className="vision-glass-card">
        <h4 className="vision-card-title">
          <Palette className="w-4 h-4 text-accent" />
          Готовые темы VisionOS (в 1 клик)
        </h4>
        <div className="theme-presets-grid" style={{ marginTop: 12 }}>
          {READY_THEMES.map(preset => (
            <button
              key={preset.id}
              type="button"
              className={clsx(
                'theme-preset-card',
                config.accent_hex.toLowerCase() === preset.accent_hex.toLowerCase() &&
                  config.mode === preset.mode &&
                  'active'
              )}
              onClick={() => applyReadyTheme(preset)}
            >
              <div
                className="theme-preset-swatch"
                style={{
                  background: preset.background_image
                    ? preset.background_image.startsWith('linear-gradient')
                      ? preset.background_image
                      : `url("${preset.background_image}") center/cover`
                    : preset.custom_theme?.bg_primary || '#111827',
                  borderColor: preset.accent_hex,
                }}
              >
                <span className="theme-preset-dot" style={{ backgroundColor: preset.accent_hex }} />
              </div>
              <div className="theme-mode-label">{preset.name}</div>
              <div className="theme-mode-description">{preset.description}</div>
            </button>
          ))}
        </div>
      </div>

      {/* Wallpaper / Background */}
      <div className="vision-glass-card">
        <h4 className="vision-card-title">
          <Image className="w-4 h-4 text-accent" />
          Фон пространства и обои
        </h4>
        <div className="background-grid" style={{ marginTop: 12 }}>
          {PRESET_BACKGROUNDS.map(bg => {
            const isGradient =
              bg.value.startsWith('linear-gradient') || bg.value.startsWith('radial-gradient');
            const previewBg = !bg.value
              ? 'var(--bg-tertiary)'
              : isGradient
              ? bg.value
              : `url("${bg.value}") center/cover`;
            return (
              <button
                key={bg.id}
                type="button"
                className={clsx('background-btn', (config.background_image || '') === bg.value && 'active')}
                style={{ background: previewBg }}
                onClick={() => emitUpdate('theme.background_image', bg.value || null, 'Фон обновлён')}
                title={bg.name}
              >
                {!bg.value ? <X className="w-4 h-4" /> : <span>{bg.name}</span>}
              </button>
            );
          })}
          <label className="background-upload" title="Загрузить картинку с ПК">
            <Plus className="w-5 h-5" />
            <span>Файл с ПК</span>
            <input
              type="file"
              accept="image/*"
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) {
                  const reader = new FileReader();
                  reader.onload = (event) => {
                    emitUpdate('theme.background_image', event.target?.result as string, 'Обои загружены');
                  };
                  reader.readAsDataURL(file);
                }
              }}
              style={{ display: 'none' }}
            />
          </label>
        </div>

        <div className="background-url-row">
          <Link className="w-4 h-4 text-muted" />
          <input
            type="text"
            className="input url-bg-input"
            value={bgUrlInput}
            onChange={e => setBgUrlInput(e.target.value)}
            placeholder="Вставьте URL картинки (https://...)"
          />
          <button
            type="button"
            className="vision-pill-btn is-primary"
            onClick={() => {
              if (bgUrlInput.trim()) {
                emitUpdate('theme.background_image', bgUrlInput.trim(), 'Обои применены');
              }
            }}
          >
            <Check className="w-4 h-4" />
            <span>Применить</span>
          </button>
          {config.background_image && (
            <button
              type="button"
              className="vision-pill-btn"
              onClick={() => {
                setBgUrlInput('');
                emitUpdate('theme.background_image', null, 'Фон убран');
              }}
            >
              Убрать
            </button>
          )}
        </div>

        {config.background_image && (
          <div className="background-controls">
            <div className="background-control">
              <label>Прозрачность фона: {Math.round(config.background_opacity * 100)}%</label>
              <input
                type="range"
                min="0"
                max="1"
                step="0.05"
                value={config.background_opacity}
                onChange={e => onUpdateConfig('theme.background_opacity', parseFloat(e.target.value))}
                className="slider"
              />
            </div>
            <div className="background-control">
              <label>Размытие фона: {config.background_blur}px</label>
              <input
                type="range"
                min="0"
                max="20"
                step="1"
                value={config.background_blur}
                onChange={e => onUpdateConfig('theme.background_blur', parseInt(e.target.value, 10))}
                className="slider"
              />
            </div>
          </div>
        )}
      </div>

      {/* Custom Colors Editor when mode === 'custom' */}
      {config.mode === 'custom' && (
        <div className="vision-glass-card">
          <h4 className="vision-card-title">Палитра Custom / Vision</h4>
          <div className="custom-colors-grid" style={{ marginTop: 12 }}>
            {[
              { key: 'bg_primary', label: 'Основной фон' },
              { key: 'bg_secondary', label: 'Панели / Стекло' },
              { key: 'bg_tertiary', label: 'Карточки / Инпуты' },
              { key: 'text_primary', label: 'Основной текст' },
              { key: 'text_secondary', label: 'Вторичный текст' },
              { key: 'border_color', label: 'Контур граней' },
            ].map(({ key, label }) => (
              <div key={key} className="custom-color-item">
                <label>{label}</label>
                <div className="custom-color-input-wrapper">
                  <input
                    type="color"
                    value={config.custom_theme?.[key as keyof CustomTheme] || '#111827'}
                    onChange={e => handleCustomColorChange(key as keyof CustomTheme, e.target.value)}
                    className="custom-color-input"
                  />
                  <input
                    type="text"
                    value={config.custom_theme?.[key as keyof CustomTheme] || '#111827'}
                    onChange={e => handleCustomColorChange(key as keyof CustomTheme, e.target.value)}
                    className="custom-color-text"
                  />
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Loading UI Presets */}
      <div className="vision-glass-card">
        <h4 className="vision-card-title">Анимация загрузки страниц</h4>
        <div className="settings-row" style={{ marginTop: 8 }}>
          <div className="settings-row-label">
            <span className="settings-row-title">Эффект приближения (Zoom-in)</span>
            <span className="settings-row-description">Плавное появление при открытии сайтов</span>
          </div>
          <label className="vision-switch">
            <input
              type="checkbox"
              checked={config.page_transition_zoom ?? false}
              onChange={e => emitUpdate('theme.page_transition_zoom', e.target.checked)}
            />
            <span className="vision-switch-track" />
          </label>
        </div>
        <div className="loading-presets-grid" style={{ marginTop: 10 }}>
          {[
            { id: 'progress', name: 'Комета', desc: 'Линия с неоновым бликом' },
            { id: 'zoom', name: 'Zoom-волна', desc: 'Мягкий пространственный импульс' },
            { id: 'shimmer', name: 'Перелив', desc: 'Градиентный блеск' },
            { id: 'orbit', name: 'Орбита', desc: 'Три плавающие точки' },
            { id: 'bars', name: 'Эквалайзер', desc: 'Полосы волны' },
            { id: 'minimal', name: 'Минимум', desc: 'Аккуратное кольцо' },
          ].map(preset => {
            const selected = (config.loading_style || 'progress') === preset.id;
            return (
              <button
                key={preset.id}
                type="button"
                className={clsx('loading-preset-card', selected && 'active')}
                onClick={() => emitUpdate('theme.loading_style', preset.id)}
              >
                <div className={clsx('loading-ui-preview', `preview-${preset.id}`)}>
                  {preset.id === 'progress' && <span className="preview-bar"><i /></span>}
                  {preset.id === 'zoom' && <span className="preview-zoom-box" />}
                  {preset.id === 'shimmer' && <span className="preview-shimmer" />}
                  {preset.id === 'orbit' && <span className="preview-orbit"><i /><i /><i /></span>}
                  {preset.id === 'bars' && <span className="preview-bars"><i /><i /><i /><i /></span>}
                  {preset.id === 'minimal' && <span className="preview-ring" />}
                </div>
                <div className="loading-preset-meta">
                  <span className="loading-preset-name">{preset.name}</span>
                  <span className="loading-preset-desc">{preset.desc}</span>
                </div>
              </button>
            );
          })}
        </div>
      </div>
    </div>
  );
};

export default ThemeEditor;
