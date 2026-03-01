#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* Stall the first real enumeration syscall without changing production code. */
DIR *opendir(const char *name)
{
    DIR *(*real_opendir)(const char *) = dlsym(RTLD_NEXT, "opendir");
    const char *marker = getenv("MFP_TEST_DISCOVERY_PID");
    if (marker && strcmp(name, "/dev/serial/by-id") == 0) {
        FILE *file = fopen(marker, "a");
        if (!file) {
            errno = EIO;
            return NULL;
        }
        fprintf(file, "%ld\n", (long)getpid());
        fclose(file);
        sleep(60);
    }
    return real_opendir(name);
}
