/* How a program of the tests asks for itself what an agent would. */
#ifndef NATIVANE_TEST_INSPECTING_H
#define NATIVANE_TEST_INSPECTING_H

#include <string.h>

#include "platform.h"

static struct sockaddr_un address = {.sun_family = AF_UNIX};

/* Sends a request and reads the line with its answer. */
static void ask(socket_type connection, const char *request, char *answer, size_t size)
{
    size_t length = 0;
    CHECK(send(connection, request, (send_size)strlen(request), 0) == (int)strlen(request));
    while (length == 0 || answer[length - 1] != '\n') {
        CHECK(length < size - 1);
        int count = (int)recv(connection, answer + length, (send_size)(size - 1 - length), 0);
        CHECK(count > 0);
        length += (size_t)count;
    }
    answer[length] = '\0';
}

/* A connection to the program of the tests itself. */
static inline socket_type connect_to_inspect(void)
{
    socket_type connection = socket(AF_UNIX, SOCK_STREAM, 0);
    CHECK(is_socket(connection));
    CHECK(connect(connection, (struct sockaddr *)&address, sizeof address) == 0);
    return connection;
}

#endif
