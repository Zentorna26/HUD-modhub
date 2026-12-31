import forms from "@tailwindcss/forms";
// Кольори, шрифти й розміри з дизайну HUD+ ModHub.
export default {
  "content": [
    "./index.html",
    "./src/**/*.tsx"
  ],
  "darkMode": "class",
  "theme": {
    "extend": {
      "colors": {
        "primary": "#57F1DB",
        "on-primary": "#003731",
        "primary-container": "#1A4F47",
        "on-primary-container": "#B8EDE2",
        "secondary": "#9CD1C6",
        "on-secondary": "#003731",
        "secondary-container": "#242B2A",
        "on-secondary-container": "#DDE4E1",
        "tertiary": "#FFD1AA",
        "on-tertiary": "#4B2800",
        "background": "#0E1513",
        "on-background": "#DDE4E1",
        "surface": "#0E1513",
        "surface-dim": "#09100E",
        "surface-bright": "#333B39",
        "surface-container-lowest": "#09100E",
        "surface-container-low": "#161D1B",
        "surface-container": "#1A211F",
        "surface-container-high": "#242B2A",
        "surface-container-highest": "#2F3634",
        "on-surface": "#DDE4E1",
        "on-surface-variant": "#BACAC5",
        "outline": "#859490",
        "outline-variant": "#3C4A46",
        "success": "#34D399",
        "on-success": "#00291B",
        "warning": "#FBBF24",
        "on-warning": "#2D1B00",
        "error": "#FFB4AB",
        "on-error": "#690005",
        "error-container": "#93000A",
        "on-error-container": "#FFDAD6"
      },
      "borderRadius": {
        "sm": "6px",
        "DEFAULT": "8px",
        "md": "12px",
        "lg": "16px",
        "xl": "20px",
        "full": "9999px"
      },
      "spacing": {
        "gutter-xs": "4px",
        "gutter-sm": "8px",
        "gutter-md": "16px",
        "gutter-lg": "24px",
        "gutter-xl": "32px",
        "section": "40px",
        "page-margin": "32px"
      },
      "fontFamily": {
        "display": [
          "\"Mulish\"",
          "sans-serif"
        ],
        "headline": [
          "\"Mulish\"",
          "sans-serif"
        ],
        "title": [
          "\"Mulish\"",
          "sans-serif"
        ],
        "body": [
          "\"Commissioner\"",
          "sans-serif"
        ],
        "label": [
          "\"Commissioner\"",
          "sans-serif"
        ],
        "mono": [
          "\"Source Code Pro\"",
          "monospace"
        ]
      },
      "fontSize": {
        "display-lg": [
          "36px",
          {
            "lineHeight": "44px",
            "letterSpacing": "-0.5px",
            "fontWeight": "700"
          }
        ],
        "display-lg-mobile": [
          "28px",
          {
            "lineHeight": "34px",
            "letterSpacing": "-0.25px",
            "fontWeight": "700"
          }
        ],
        "headline-lg": [
          "24px",
          {
            "lineHeight": "32px",
            "letterSpacing": "-0.25px",
            "fontWeight": "700"
          }
        ],
        "headline-md": [
          "20px",
          {
            "lineHeight": "28px",
            "letterSpacing": "0px",
            "fontWeight": "600"
          }
        ],
        "title-md": [
          "16px",
          {
            "lineHeight": "24px",
            "letterSpacing": "0px",
            "fontWeight": "600"
          }
        ],
        "body-md": [
          "14px",
          {
            "lineHeight": "22px",
            "letterSpacing": "0px",
            "fontWeight": "400"
          }
        ],
        "body-sm": [
          "12px",
          {
            "lineHeight": "18px",
            "letterSpacing": "0.1px",
            "fontWeight": "400"
          }
        ],
        "label-lg": [
          "14px",
          {
            "lineHeight": "20px",
            "letterSpacing": "0.1px",
            "fontWeight": "600"
          }
        ],
        "label-sm": [
          "12px",
          {
            "lineHeight": "16px",
            "letterSpacing": "0.4px",
            "fontWeight": "600"
          }
        ],
        "mono-md": [
          "13px",
          {
            "lineHeight": "18px",
            "letterSpacing": "0px",
            "fontWeight": "500"
          }
        ],
        "mono-sm": [
          "12px",
          {
            "lineHeight": "16px",
            "letterSpacing": "0.2px",
            "fontWeight": "500"
          }
        ]
      },
      "transitionDuration": {
        "state-change": "120ms",
        "surface-enter": "220ms",
        "surface-exit": "150ms"
      },
      "transitionDelay": {
        "state-change": "0ms",
        "surface-enter": "0ms",
        "surface-exit": "0ms"
      },
      "transitionTimingFunction": {
        "state-change": "ease-out",
        "surface-enter": "cubic-bezier(0.2, 0, 0, 1)",
        "surface-exit": "cubic-bezier(0.3, 0, 1, 1)"
      }
    }
  },
  "plugins": [forms]
};
