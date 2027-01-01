/* win_scale.h - the numbers of windows drawn in real pixels (docs/ui-scale.md, "Windows"), shared by win.h
 * and the system call interface. rust/meokit repeats them. */
#pragma once

#define C3_WIN_F_REAL_PIXELS 512u       /* WIN_F_REAL_PIXELS: the app draws the window's buffer in real pixels */
#define C3_WIN_EV_SCALE      23         /* WIN_EV_SCALE */
#define C3_WIN_SURFACE_SCALED_NR 0x1120 /* C3_win_surface_scaled; 0x1120 - 0x112F are the interface size's */
#define C3_UI_SCALE_PREPARE_NR   0x1121 /* C3_ui_scale_prepare */
