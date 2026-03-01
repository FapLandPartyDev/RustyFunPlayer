#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>

static atomic_int issued;

static int target(int fd)
{
    const char *name = getenv("MFP_REVIEW_PTY");
    if (!name) return 0;
    char descriptor[64], path[256];
    snprintf(descriptor, sizeof descriptor, "/proc/self/fd/%d", fd);
    const ssize_t len = readlink(descriptor, path, sizeof path - 1);
    if (len < 0) return 0;
    path[len] = '\0';
    return strcmp(name, path) == 0;
}

ssize_t write(int fd, const void *data, size_t size)
{
    ssize_t (*original)(int, const void *, size_t) = dlsym(RTLD_NEXT, "write");
    const char *mark = getenv("MFP_REVIEW_PRESSURE_MARK");
    const char *release = getenv("MFP_REVIEW_PRESSURE_RELEASE");
    if (!mark || !release || access(release, F_OK) == 0 || !target(fd))
        return original(fd,data,size);
    const int partial = getenv("MFP_REVIEW_PRESSURE_PARTIAL") != NULL;
    const int matches = (size>=7 && !memcmp(data,"L06199I",7));
    if (!matches && !(partial && atomic_load(&issued)))
        return original(fd,data,size);
    int unset = 0;
    if (atomic_compare_exchange_strong(&issued,&unset,1)) {
        const ssize_t sent = partial ? original(fd,data,2) : -1;
        int marker = open(mark, O_CREAT | O_WRONLY | O_CLOEXEC, 0600);
        if (marker >= 0) (void)close(marker);
        if (partial) return sent;
    }
    nanosleep(&(struct timespec){ .tv_nsec = 500000 }, NULL);
    errno = EAGAIN;
    return -1;
}
