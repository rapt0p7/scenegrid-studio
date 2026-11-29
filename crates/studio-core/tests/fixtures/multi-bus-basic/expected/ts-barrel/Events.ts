export default {
  "ui_click": {
    "actions": [
      {
        "type": "play",
        "target": "click_sfx"
      },
      {
        "type": "stop",
        "target": "ambient_loop",
        "options": {
          "allowTail": true,
          "fadeOut": 250.0
        }
      }
    ]
  }
} as const;
