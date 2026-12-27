/* What inspect.c needs of the system: a directory for the sockets, and the names that
   Unix and Windows have for the rest. */
#ifndef NATIVANE_TEST_PLATFORM_H
#define NATIVANE_TEST_PLATFORM_H

#include <pthread.h>
#include <stdio.h>

#include "support.h"

#ifdef _WIN32

#include <winsock2.h>

#include <afunix.h>

typedef SOCKET socket_type;
typedef int send_size;
#define is_socket(socket) ((socket) != INVALID_SOCKET)
#define close_socket closesocket

static char directory[MAX_PATH];

static inline void set_variable(const char *name, const char *value)
{
    CHECK(_putenv_s(name, value) == 0);
}

static inline int exists(const char *path)
{
    return GetFileAttributesA(path) != INVALID_FILE_ATTRIBUTES;
}

/* Programs that run as administrator have a directory of their own. */
static inline const char *directory_of_sockets(void)
{
    HANDLE token;
    TOKEN_ELEVATION elevation = {0};
    DWORD size;
    CHECK(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token));
    CHECK(GetTokenInformation(token, TokenElevation, &elevation, sizeof elevation, &size));
    CloseHandle(token);
    return elevation.TokenIsElevated ? "nativane-elevated" : "nativane";
}

/* Makes an empty directory for the sockets, and says where that of this process will
   be. */
static inline void make_place(char *socket, size_t size)
{
    char temporary[MAX_PATH];
    WSADATA data;
    CHECK(WSAStartup(MAKEWORD(2, 2), &data) == 0);
    CHECK(GetTempPathA(sizeof temporary, temporary) != 0);
    snprintf(directory, sizeof directory, "%snativane-test-%lu", temporary, GetCurrentProcessId());
    CHECK(CreateDirectoryA(directory, NULL));
    set_variable("LOCALAPPDATA", directory);
    int length = snprintf(socket, size, "%s\\%s\\%lu.sock", directory, directory_of_sockets(),
                          GetCurrentProcessId());
    CHECK(length > 0 && (size_t)length < size);
}

/* The access list of a directory is tested in nativane-inspect. Here it is one that
   cannot be made, as a file has its name. */
static inline void open_place_to_others(void)
{
    char path[MAX_PATH + 32], moved[MAX_PATH + 32];
    snprintf(path, sizeof path, "%s\\%s", directory, directory_of_sockets());
    snprintf(moved, sizeof moved, "%s\\before", directory);
    CHECK(MoveFileA(path, moved));
    HANDLE file = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
    CHECK(file != INVALID_HANDLE_VALUE);
    CloseHandle(file);
}

static inline void remove_place(void)
{
    char command[MAX_PATH + 32];
    snprintf(command, sizeof command, "rmdir /s /q \"%s\"", directory);
    CHECK(system(command) == 0);
}

#else

#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

typedef int socket_type;
typedef size_t send_size;
#define is_socket(socket) ((socket) >= 0)
#define close_socket close

static char directory[] = "/tmp/nativane-test-XXXXXX";

static inline void set_variable(const char *name, const char *value)
{
    CHECK(setenv(name, value, 1) == 0);
}

static inline int exists(const char *path)
{
    return access(path, F_OK) == 0;
}

static inline void make_place(char *socket, size_t size)
{
    CHECK(mkdtemp(directory) != NULL);
    snprintf(socket, size, "%s/nativane/%ld.sock", directory, (long)getpid());
    set_variable("XDG_RUNTIME_DIR", directory);
}

/* The directory of the sockets is in one now that others may write to. */
static inline void open_place_to_others(void)
{
    CHECK(chmod(directory, 0777) == 0);
}

static inline void remove_place(void)
{
    char command[64];
    CHECK(chmod(directory, 0700) == 0);
    snprintf(command, sizeof command, "rm -r %s", directory);
    CHECK(system(command) == 0);
}

#endif

#endif
