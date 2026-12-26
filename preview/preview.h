/* preview.h - what the parts of the preview library share. See docs/sdk-design.md, "Preview on the Mac". */
#pragma once

/* 1 in dark mode, 0 in light mode */
int  preview_dark(void);
/* Switch between dark and light; apps see it as a changed setting */
void preview_toggle_dark(void);
