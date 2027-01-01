/* Cameras for programs (include/camera.h): the two calls and the requests on the descriptor. Results: 0, a
 * count or a descriptor, or a negative errno. The Rust module meokit::camera is the interface apps use. */
#include "c3os.h"
#include "c3sys.h"
#include "camera.h"

int c3_cam_list(struct cam_info *out, int max)          { return (int)SC2(C3_cam_list, out, max); }
int c3_cam_open(uint32_t id)                            { return (int)SC1(C3_cam_open, id); }
int c3_cam_ioctl(int fd, unsigned long req, void *arg)  { return (int)SC3(SYS_ioctl, fd, req, arg); }
int c3_cam_close(int fd)                                { return (int)SC1(SYS_close, fd); }
