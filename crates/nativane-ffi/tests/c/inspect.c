/* The program is inspected as it is, started with NATIVANE_INSPECT=1: another
   program finds its socket, reads the tree and clicks a button. The library in
   these tests is built with inspection. */

#include "platform.h"
#include "support.h"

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

static void quit(void *user_data, nva_node button)
{
    (void)button;
    CHECK(nva_app_quit(*(nva_app *)user_data) == NVA_OK);
}

static nva_app app_with_a_button(nva_app *app)
{
    *app = test_app();
    nva_node window = nva_window_new(*app), button = nva_button_new(*app);
    CHECK(nva_button_set_id(button, "quit", NVA_STRLEN) == NVA_OK);
    CHECK(nva_button_set_text(button, "Quit", NVA_STRLEN) == NVA_OK);
    CHECK(nva_button_on_click(button, quit, app, NULL) == NVA_OK);
    CHECK(nva_node_append(window, button) == NVA_OK);
    return *app;
}

/* What another process would do. */
static void *inspect(void *user_data)
{
    static char answer[1 << 16];
    (void)user_data;
    socket_type connection = socket(AF_UNIX, SOCK_STREAM, 0);
    CHECK(is_socket(connection));
    CHECK(connect(connection, (struct sockaddr *)&address, sizeof address) == 0);
    ask(connection, "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tree\"}\n", answer, sizeof answer);
    CHECK(strstr(answer, "\"kind\":\"Button\"") != NULL);
    CHECK(strstr(answer, "\"text\":\"Quit\"") != NULL);
#if !defined GTK && !defined APPKIT
    /* The socket is that of the process, and those two have only one thread. */
    nva_app other;
    CHECK_REFUSED(nva_app_run(app_with_a_button(&other)), NVA_ERROR_PLATFORM);
    CHECK(strstr(nva_last_error_message(), "in use already") != NULL);
#endif
    ask(connection,
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"action\","
        "\"params\":{\"target\":\"quit\",\"action\":\"click\"}}\n",
        answer, sizeof answer);
    /* Sent though the application has ended with the click. */
    CHECK(strstr(answer, "\"node\":null") != NULL);
    close_socket(connection);
    return NULL;
}

static void start_inspecting(void *user_data)
{
    /* It listens from the start. */
    CHECK(exists(address.sun_path));
    CHECK(pthread_create(user_data, NULL, inspect, NULL) == 0);
}

int main(void)
{
    nva_app app;
    pthread_t thread;
    make_place(address.sun_path, sizeof address.sun_path);

    /* Not unless the environment asks for it. */
    set_variable("NATIVANE_INSPECT", "");
    CHECK(nva_app_quit(app_with_a_button(&app)) == NVA_OK && nva_app_run(app) == NVA_OK);
    CHECK(!exists(address.sun_path));

    /* One application after the other. */
    set_variable("NATIVANE_INSPECT", "1");
    for (int i = 0; i < 2; i++) {
        app_with_a_button(&app);
        CHECK(nva_app_post(app, start_inspecting, &thread, NULL) == NVA_OK);
        CHECK(nva_app_run(app) == NVA_OK);
        CHECK(pthread_join(thread, NULL) == 0);
        CHECK(!exists(address.sun_path));
    }

    /* Where nobody else can be kept out, it does not start at all. */
    open_place_to_others();
    CHECK_REFUSED(nva_app_run(app_with_a_button(&app)), NVA_ERROR_PLATFORM);
    CHECK(strstr(nva_last_error_message(), "inspection") != NULL);
    CHECK_REFUSED(nva_app_quit(app), NVA_ERROR_ENDED);

    remove_place();
    return 0;
}
