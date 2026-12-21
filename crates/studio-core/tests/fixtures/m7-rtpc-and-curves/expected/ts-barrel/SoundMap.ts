export default {
  "engine_loop": {
    "busId": "sfx",
    "isLoop": true,
    "hasPanner": true,
    "rtpc": {
      "pan": {
        "gameParam": "intensity",
        "curve": [
          {
            "x": 0.0,
            "y": -0.5
          },
          {
            "x": 0.5,
            "y": 0.0
          },
          {
            "x": 1.0,
            "y": 0.5
          }
        ],
        "smoothing": 35.0
      },
      "pitch": {
        "gameParam": "rpm",
        "curve": {
          "type": "exponential",
          "minX": 0.0,
          "maxX": 1.0,
          "minY": 0.75,
          "maxY": 2.0
        },
        "smoothing": 25.0
      }
    }
  },
  "step_dirt": {
    "busId": "sfx"
  },
  "step_metal": {
    "busId": "sfx"
  },
  "surface_step": {
    "isSwitch": true,
    "busId": "sfx",
    "switchGroup": "surface",
    "switches": {
      "0": "step_dirt",
      "1": "step_metal"
    },
    "defaultSwitch": "step_dirt",
    "hysteresis": 0.1,
    "rtpc": {
      "gain": {
        "gameParam": "intensity",
        "curve": {
          "type": "logarithmic",
          "minX": 0.0,
          "maxX": 1.0,
          "minY": 0.5,
          "maxY": 1.0
        },
        "smoothing": 30.0
      }
    }
  }
} as const;
