// ============================================================================
// Theme Editor Component
// Beautiful theme customization with colors, backgrounds, and live preview
// ============================================================================

import React, { useState } from 'react';
import {
  Palette,
  Sun,
  Moon,
  Monitor,
  Square,
  Layers,
  Image,
  Type,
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
  THEME_MODES,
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
}

interface ThemeEditorProps {
  config: ThemeConfig;
  onUpdateConfig: (key: string, value: any) => void;
}

export const ThemeEditor: React.FC<ThemeEditorProps> = ({ config, onUpdateConfig }) => {
  const [bgUrlInput, setBgUrlInput] = useState(
    config.background_image && config.background_image.startsWith('http')
      ? config.background_image
      : ''
  );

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
  };

  const handleModeChange = (mode: string) => {
    onUpdateConfig('theme.mode', mode);
  };

  const handleAccentChange = (color: string) => {
    onUpdateConfig('theme.accent_hex', color);
  };

  const handleCustomColorChange = (key: keyof CustomTheme, value: string) => {
    const customTheme = config.custom_theme || {
      id: 'custom',
      name: 'Custom Theme',
      accent_hex: config.accent_hex,
      bg_primary: '#111827',
      bg_secondary: '#1f2937',
      bg_tertiary: '#374151',
      text_primary: '#f9fafb',
      text_secondary: '#d1d5db',
      text_muted: '#9ca3af',
      border_color: '#4b5563',
      background_opacity: 0.1,
      background_blur: 0,
    };
    onUpdateConfig('theme.custom_theme', { ...customTheme, [key]: value });
  };

  const handleBackgroundChange = (background: string) => {
    onUpdateConfig('theme.background_image', background || null);
  };

  const handleOpacityChange = (opacity: number) => {
    onUpdateConfig('theme.background_opacity', opacity);
  };

  const handleBlurChange = (blur: number) => {
    onUpdateConfig('theme.background_blur', blur);
  };

  const handleRadiusChange = (radius: number) => {
    onUpdateConfig('theme.border_radius_px', radius);
  };

  const handleScaleChange = (scale: number) => {
    onUpdateConfig('theme.ui_scale', scale);
  };

  const handleFontFamilyChange = (font: string) => {
    onUpdateConfig('theme.font_family', font);
  };

  const handleFontSizeChange = (size: number) => {
    onUpdateConfig('theme.font_size_base', size);
  };

  const exportTheme = () => {
    const theme = {
      mode: config.mode,
      accent_hex: config.accent_hex,
      border_radius_px: config.border_radius_px,
      ui_scale: config.ui_scale,
      font_family: config.font_family,
      font_size_base: config.font_size_base,
      custom_theme: config.custom_theme,
      background_image: config.background_image,
      background_opacity: config.background_opacity,
      background_blur: config.background_blur,
    };
    const blob = new Blob([JSON.stringify(theme, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `browser-theme-${Date.now()}.json`;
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
        if (theme.mode) onUpdateConfig('theme.mode', theme.mode);
        if (theme.accent_hex) onUpdateConfig('theme.accent_hex', theme.accent_hex);
        if (theme.border_radius_px) onUpdateConfig('theme.border_radius_px', theme.border_radius_px);
        if (theme.ui_scale) onUpdateConfig('theme.ui_scale', theme.ui_scale);
        if (theme.font_family) onUpdateConfig('theme.font_family', theme.font_family);
        if (theme.font_size_base) onUpdateConfig('theme.font_size_base', theme.font_size_base);
        if (theme.custom_theme) onUpdateConfig('theme.custom_theme', theme.custom_theme);
        if (theme.background_image) onUpdateConfig('theme.background_image', theme.background_image);
        if (theme.background_opacity) onUpdateConfig('theme.background_opacity', theme.background_opacity);
        if (theme.background_blur) onUpdateConfig('theme.background_blur', theme.background_blur);
      } catch (err) {
        console.error('Failed to import theme:', err);
      }
    };
    reader.readAsText(file);
  };

  return (
    <div className="theme-editor">
      <div className="theme-editor-header">
        <h3 className="theme-editor-title">
          <Palette className="w-5 h-5" />
          Appearance & Themes
        </h3>
        <div className="theme-editor-actions">
          <button className="btn btn-secondary btn-sm" onClick={exportTheme} title="Export theme">
            <Download className="w-4 h-4 mr-1" />
            Export
          </button>
          <label className="btn btn-secondary btn-sm" title="Import theme">
            <Upload className="w-4 h-4 mr-1" />
            Import
            <input type="file" accept=".json" onChange={importTheme} style={{ display: 'none' }} />
          </label>
        </div>
      </div>

      <div className="theme-editor-content">
        {/* Ready-made 1-Click Themes */}
        <div className="theme-section">
          <h4 className="theme-section-title">
            <Sparkles className="w-4 h-4 inline-block mr-1" />
            Готовые темы (в 1 клик)
          </h4>
          <div className="theme-presets-grid">
            {READY_THEMES.map(preset => (
              <button
                key={preset.id}
                className={clsx(
                  'theme-preset-card',
                  config.accent_hex === preset.accent_hex && config.mode === preset.mode && 'active'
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
                  <span
                    className="theme-preset-dot"
                    style={{ backgroundColor: preset.accent_hex }}
                  />
                </div>
                <div className="theme-mode-label">{preset.name}</div>
                <div className="theme-mode-description">{preset.description}</div>
              </button>
            ))}
          </div>
        </div>

        {/* Theme Mode Selection */}
        <div className="theme-section">
          <h4 className="theme-section-title">Theme Mode</h4>
          <div className="theme-mode-grid">
            {THEME_MODES.map(mode => (
              <button
                key={mode.value}
                className={clsx('theme-mode-card', config.mode === mode.value && 'active')}
                onClick={() => handleModeChange(mode.value)}
              >
                <div className="theme-mode-icon">
                  {mode.value === 'light' && <Sun className="w-6 h-6" />}
                  {mode.value === 'dark' && <Moon className="w-6 h-6" />}
                  {mode.value === 'system' && <Monitor className="w-6 h-6" />}
                  {mode.value === 'amoled' && <Square className="w-6 h-6" />}
                  {mode.value === 'translucent' && <Layers className="w-6 h-6" />}
                  {mode.value === 'custom' && <Palette className="w-6 h-6" />}
                </div>
                <div className="theme-mode-label">{mode.label}</div>
                <div className="theme-mode-description">{mode.description}</div>
              </button>
            ))}
          </div>
        </div>

        {/* Accent Color */}
        <div className="theme-section">
          <h4 className="theme-section-title">Accent Color</h4>
          <div className="accent-color-grid">
            {DEFAULT_ACCENT_COLORS.map(color => (
              <button
                key={color.value}
                className={clsx('accent-color-btn', config.accent_hex === color.value && 'active')}
                style={{ backgroundColor: color.value }}
                onClick={() => handleAccentChange(color.value)}
                title={color.name}
              >
                {config.accent_hex === color.value && <Check className="w-4 h-4 text-white" />}
              </button>
            ))}
            <div className="accent-color-custom">
              <input
                type="color"
                value={config.accent_hex}
                onChange={e => handleAccentChange(e.target.value)}
                className="accent-color-input"
              />
              <span className="accent-color-value">{config.accent_hex}</span>
            </div>
          </div>
        </div>

        {/* Background Image */}
        <div className="theme-section">
          <h4 className="theme-section-title">
            <Image className="w-4 h-4 inline-block mr-1" />
            Background
          </h4>
          <div className="background-grid">
            {PRESET_BACKGROUNDS.map(bg => {
              const isGradient = bg.value.startsWith('linear-gradient') || bg.value.startsWith('radial-gradient');
              const previewBg = !bg.value
                ? 'var(--bg-tertiary)'
                : isGradient
                ? bg.value
                : `url("${bg.value}") center/cover`;
              return (
                <button
                  key={bg.id}
                  className={clsx('background-btn', (config.background_image || '') === bg.value && 'active')}
                  style={{ background: previewBg }}
                  onClick={() => handleBackgroundChange(bg.value)}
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
                      handleBackgroundChange(event.target?.result as string);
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
              className="btn btn-primary btn-sm"
              onClick={() => {
                if (bgUrlInput.trim()) {
                  handleBackgroundChange(bgUrlInput.trim());
                }
              }}
            >
              Применить
            </button>
            {config.background_image && (
              <button
                className="btn btn-secondary btn-sm"
                onClick={() => {
                  setBgUrlInput('');
                  handleBackgroundChange('');
                }}
              >
                Убрать фон
              </button>
            )}
          </div>

          {config.background_image && (
            <div className="background-controls">
              <div className="background-control">
                <label>Opacity: {Math.round(config.background_opacity * 100)}%</label>
                <input
                  type="range"
                  min="0"
                  max="1"
                  step="0.05"
                  value={config.background_opacity}
                  onChange={e => handleOpacityChange(parseFloat(e.target.value))}
                  className="slider"
                />
              </div>
              <div className="background-control">
                <label>Blur: {config.background_blur}px</label>
                <input
                  type="range"
                  min="0"
                  max="20"
                  step="1"
                  value={config.background_blur}
                  onChange={e => handleBlurChange(parseInt(e.target.value))}
                  className="slider"
                />
              </div>
            </div>
          )}
        </div>

        {/* Border Radius */}
        <div className="theme-section">
          <h4 className="theme-section-title">Border Radius</h4>
          <div className="radius-control">
            <div className="radius-preview" style={{ borderRadius: `${config.border_radius_px}px` }}>
              Preview
            </div>
            <input
              type="range"
              min="0"
              max="24"
              step="1"
              value={config.border_radius_px}
              onChange={e => handleRadiusChange(parseInt(e.target.value))}
              className="slider"
            />
            <span className="radius-value">{config.border_radius_px}px</span>
          </div>
        </div>

        {/* UI Scale */}
        <div className="theme-section">
          <h4 className="theme-section-title">UI Scale</h4>
          <div className="scale-control">
            <input
              type="range"
              min="0.8"
              max="1.5"
              step="0.05"
              value={config.ui_scale}
              onChange={e => handleScaleChange(parseFloat(e.target.value))}
              className="slider"
            />
            <span className="scale-value">{Math.round(config.ui_scale * 100)}%</span>
          </div>
        </div>

        {/* Typography */}
        <div className="theme-section">
          <h4 className="theme-section-title">
            <Type className="w-4 h-4 inline-block mr-1" />
            Typography
          </h4>
          <div className="typography-controls">
            <select
              value={config.font_family}
              onChange={e => handleFontFamilyChange(e.target.value)}
              className="select"
            >
              <option value="system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif">System Default</option>
              <option value="'Inter', sans-serif">Inter</option>
              <option value="'Roboto', sans-serif">Roboto</option>
              <option value="'Open Sans', sans-serif">Open Sans</option>
              <option value="'Lato', sans-serif">Lato</option>
              <option value="'Montserrat', sans-serif">Montserrat</option>
              <option value="'Poppins', sans-serif">Poppins</option>
              <option value="'Source Sans Pro', sans-serif">Source Sans Pro</option>
              <option value="'Nunito', sans-serif">Nunito</option>
              <option value="'Work Sans', sans-serif">Work Sans</option>
            </select>
            <div className="font-size-control">
              <label>Base Size: {config.font_size_base}px</label>
              <input
                type="range"
                min="12"
                max="20"
                step="1"
                value={config.font_size_base}
                onChange={e => handleFontSizeChange(parseInt(e.target.value))}
                className="slider"
              />
            </div>
          </div>
        </div>

        {/* Custom Theme Editor */}
        {config.mode === 'custom' && (
          <div className="theme-section">
            <h4 className="theme-section-title">Custom Theme Colors</h4>
            <div className="custom-colors-grid">
              {[
                { key: 'bg_primary', label: 'Background Primary' },
                { key: 'bg_secondary', label: 'Background Secondary' },
                { key: 'bg_tertiary', label: 'Background Tertiary' },
                { key: 'text_primary', label: 'Text Primary' },
                { key: 'text_secondary', label: 'Text Secondary' },
                { key: 'text_muted', label: 'Text Muted' },
                { key: 'border_color', label: 'Border Color' },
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

        {/* Glassmorphism & Glow */}
        <div className="theme-section">
          <h4 className="theme-section-title">
            <Sparkles className="w-4 h-4 inline-block mr-1" />
            Стекло и Свечение (Glass &amp; Glow)
          </h4>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Эффект матового стекла</span>
              <span className="settings-row-description">Прозрачные панели с размытием фона (вкладки, меню, адресная строка)</span>
            </div>
            <label className="switch">
              <input
                type="checkbox"
                className="switch-input"
                checked={config.glass_enabled ?? true}
                onChange={e => onUpdateConfig('theme.glass_enabled', e.target.checked)}
              />
              <span className="switch-slider" />
            </label>
          </div>
          {(config.glass_enabled ?? true) && (
            <>
              <div className="glass-material-grid">
                {[
                  {
                    id: 'frosted' as const,
                    name: 'Frosted',
                    tag: 'visionOS',
                    desc: 'Атласное матовое стекло с бликом',
                    icon: 'fa-solid fa-snowflake',
                  },
                  {
                    id: 'clear' as const,
                    name: 'Clear',
                    tag: 'iOS Liquid',
                    desc: 'Чистое стекло и яркая рефракция граней',
                    icon: 'fa-solid fa-droplet',
                  },
                  {
                    id: 'blur' as const,
                    name: 'Blur',
                    tag: 'One UI',
                    desc: 'Глубокое мягкое размытие и дымка',
                    icon: 'fa-solid fa-circle-half-stroke',
                  },
                ].map(mat => {
                  const active = (config.glass_style || 'frosted') === mat.id;
                  return (
                    <button
                      key={mat.id}
                      type="button"
                      className={clsx('glass-material-card', `mat-${mat.id}`, active && 'active')}
                      onClick={() => onUpdateConfig('theme.glass_style', mat.id)}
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
              <div className="background-controls">
                <div className="background-control">
                <label>Непрозрачность стекла: {Math.round((config.glass_opacity ?? 0.78) * 100)}%</label>
                <input
                  type="range"
                  min="0.45"
                  max="0.96"
                  step="0.02"
                  value={config.glass_opacity ?? 0.78}
                  onChange={e => onUpdateConfig('theme.glass_opacity', parseFloat(e.target.value))}
                  className="slider"
                />
              </div>
              <div className="background-control">
                <label>Размытие стекла (Blur): {config.glass_blur ?? 16}px</label>
                <input
                  type="range"
                  min="0"
                  max="32"
                  step="1"
                  value={config.glass_blur ?? 16}
                  onChange={e => onUpdateConfig('theme.glass_blur', parseInt(e.target.value, 10))}
                  className="slider"
                />
              </div>
              </div>
            </>
          )}

          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Неоновое свечение интерфейса</span>
              <span className="settings-row-description">Мягкое свечение активной вкладки, адресной строки, кнопок и прогресс-бара</span>
            </div>
            <label className="switch">
              <input
                type="checkbox"
                className="switch-input"
                checked={config.glow_enabled ?? true}
                onChange={e => onUpdateConfig('theme.glow_enabled', e.target.checked)}
              />
              <span className="switch-slider" />
            </label>
          </div>
          {(config.glow_enabled ?? true) && (
            <div className="background-controls">
              <div className="background-control">
                <label>Сила свечения: {Math.round((config.glow_intensity ?? 0.6) * 100)}%</label>
                <input
                  type="range"
                  min="0"
                  max="1"
                  step="0.05"
                  value={config.glow_intensity ?? 0.6}
                  onChange={e => onUpdateConfig('theme.glow_intensity', parseFloat(e.target.value))}
                  className="slider"
                />
              </div>
            </div>
          )}
        </div>

        {/* Loading UI Animations */}
        <div className="theme-section">
          <h4 className="theme-section-title">Анимация загрузки страниц (Loading UI)</h4>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Эффект приближения страницы</span>
              <span className="settings-row-description">Плавное увеличение (zoom-in) при открытии сайтов</span>
            </div>
            <label className="switch">
              <input
                type="checkbox"
                className="switch-input"
                checked={config.page_transition_zoom ?? true}
                onChange={e => onUpdateConfig('theme.page_transition_zoom', e.target.checked)}
              />
              <span className="switch-slider" />
            </label>
          </div>
          <div className="loading-presets-grid">
            {[
              { id: 'progress', name: 'Прогресс-бар со свечением', desc: 'Линия с кометой в цвете темы' },
              { id: 'zoom', name: 'Zoom-волна', desc: 'Увеличение + мягкий импульс' },
              { id: 'shimmer', name: 'Неоновый перелив', desc: 'Бегущий градиент loading-ui' },
              { id: 'orbit', name: 'Орбита точек', desc: 'Три плавающие точки темы' },
              { id: 'bars', name: 'Эквалайзер', desc: 'Динамические полосы волны' },
              { id: 'minimal', name: 'Строгий минимум', desc: 'Тонкое ровное кольцо' },
            ].map(preset => {
              const selected = (config.loading_style || 'progress') === preset.id;
              return (
                <button
                  key={preset.id}
                  type="button"
                  className={clsx('loading-preset-card', selected && 'active')}
                  onClick={() => onUpdateConfig('theme.loading_style', preset.id)}
                >
                  <div className={clsx('loading-ui-preview', `preview-${preset.id}`)}>
                    {preset.id === 'progress' && <span className="preview-bar"><i /></span>}
                    {preset.id === 'zoom' && <span className="preview-zoom-box" />}
                    {preset.id === 'shimmer' && <span className="preview-shimmer" />}
                    {preset.id === 'orbit' && (
                      <span className="preview-orbit"><i /><i /><i /></span>
                    )}
                    {preset.id === 'bars' && (
                      <span className="preview-bars"><i /><i /><i /><i /></span>
                    )}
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

        {/* Animations */}
        <div className="theme-section">
          <h4 className="theme-section-title">Animations</h4>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Enable animations</span>
              <span className="settings-row-description">Smooth transitions and micro-interactions</span>
            </div>
            <label className="switch">
              <input
                type="checkbox"
                className="switch-input"
                checked={config.animations}
                onChange={e => onUpdateConfig('theme.animations', e.target.checked)}
              />
              <span className="switch-slider" />
            </label>
          </div>
          <div className="settings-row">
            <div className="settings-row-label">
              <span className="settings-row-title">Reduced motion</span>
              <span className="settings-row-description">Respect system reduced motion preference</span>
            </div>
            <label className="switch">
              <input
                type="checkbox"
                className="switch-input"
                checked={config.reduced_motion}
                onChange={e => onUpdateConfig('theme.reduced_motion', e.target.checked)}
              />
              <span className="switch-slider" />
            </label>
          </div>
        </div>

        {/* Preview */}
        <div className="theme-section">
          <h4 className="theme-section-title">Preview</h4>
          <div className="theme-preview" style={{
            backgroundColor: config.custom_theme?.bg_primary || 'var(--bg-primary)',
            color: config.custom_theme?.text_primary || 'var(--text-primary)',
            borderRadius: `${config.border_radius_px}px`,
            border: `1px solid ${config.custom_theme?.border_color || 'var(--border-color)'}`,
          }}>
            <div className="preview-header" style={{
              backgroundColor: config.custom_theme?.bg_secondary || 'var(--bg-secondary)',
              borderBottom: `1px solid ${config.custom_theme?.border_color || 'var(--border-color)'}`,
            }}>
              <div className="preview-tabs">
                <div className="preview-tab active" style={{ backgroundColor: config.custom_theme?.bg_primary || 'var(--bg-primary)' }}>
                  <span>Tab 1</span>
                </div>
                <div className="preview-tab" style={{ backgroundColor: config.custom_theme?.bg_secondary || 'var(--bg-secondary)' }}>
                  <span>Tab 2</span>
                </div>
              </div>
            </div>
            <div className="preview-content">
              <div className="preview-toolbar" style={{ backgroundColor: config.custom_theme?.bg_secondary || 'var(--bg-secondary)' }}>
                <div className="preview-address-bar" style={{
                  backgroundColor: config.custom_theme?.bg_tertiary || 'var(--bg-tertiary)',
                  border: `1px solid ${config.custom_theme?.border_color || 'var(--border-color)'}`,
                }}>
                  <span style={{ color: config.custom_theme?.text_muted || 'var(--text-muted)' }}>https://example.com</span>
                </div>
              </div>
              <div className="preview-body">
                <p style={{ color: config.custom_theme?.text_primary || 'var(--text-primary)' }}>
                  This is how your browser will look with these settings.
                </p>
                <p style={{ color: config.custom_theme?.text_secondary || 'var(--text-secondary)' }}>
                  Secondary text color example.
                </p>
                <button style={{
                  backgroundColor: config.accent_hex,
                  color: '#ffffff',
                  borderRadius: `${config.border_radius_px}px`,
                }}>
                  Accent Button
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};

export default ThemeEditor;