#define _GNU_SOURCE
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <sys/syscall.h>
#include <unistd.h>

static char arm_file[PATH_MAX], entered_file[PATH_MAX], release_file[PATH_MAX], exited_file[PATH_MAX];
static pthread_t gui;

static void note(const char *path)
{
    int fd = open(path, O_CREAT | O_WRONLY | O_CLOEXEC, 0600);
    if (fd >= 0) {
        (void)write(fd, "1\n", 2);
        (void)close(fd);
    }
}

static void hold_gui(int signal)
{
    (void)signal;
    int entered = open(entered_file, O_CREAT | O_WRONLY | O_CLOEXEC, 0600);
    if (entered >= 0) {
        const pid_t identities[2] = {getpid(), (pid_t)syscall(SYS_gettid)};
        (void)write(entered, identities, sizeof identities);
        (void)close(entered);
    }
    const struct timespec step = {0, 10000000};
    for (int n = 0; n < 1400 && access(release_file, F_OK) != 0; ++n)
        (void)nanosleep(&step, NULL);
    note(exited_file);
}

static void *monitor(void *unused)
{
    (void)unused;
    const struct timespec step = {0, 10000000};
    for (int n = 0; n < 4200; ++n) {
        if (access(arm_file, F_OK) == 0) {
            (void)pthread_kill(gui, SIGUSR2);
            return NULL;
        }
        (void)nanosleep(&step, NULL);
    }
    return NULL;
}

__attribute__((constructor))
static void install(void)
{
    const char *root = getenv("MFP_REVIEW_GUARD_GUI");
    if (!root) return;
    char executable[PATH_MAX];
    ssize_t n = readlink("/proc/self/exe", executable, sizeof(executable)-1);
    if (n < 1) return;
    executable[n] = '\0';
    const char *name = strrchr(executable, '/');
    if (!name || (strcmp(name+1, "source-delivery-guard-app") && strcmp(name+1, ".multifunplayer-wrapped")))
        return;
    snprintf(arm_file, sizeof(arm_file), "%s/arm", root);
    snprintf(entered_file, sizeof(entered_file), "%s/entered", root);
    snprintf(release_file, sizeof(release_file), "%s/release", root);
    snprintf(exited_file, sizeof(exited_file), "%s/exited", root);
    gui = pthread_self();
    struct sigaction action = {0};
    action.sa_handler = hold_gui;
    action.sa_flags = SA_RESTART;
    sigemptyset(&action.sa_mask);
    if (sigaction(SIGUSR2, &action, NULL) != 0) return;
    pthread_t thread;
    if (pthread_create(&thread, NULL, monitor, NULL) == 0) (void)pthread_detach(thread);
}
