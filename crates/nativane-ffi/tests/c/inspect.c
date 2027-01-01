/* The program is inspected as it is, started with NATIVANE_INSPECT=1: another
   program finds its socket, reads the tree and clicks a button. The library in
   these tests is built with inspection. */

#include "inspecting.h"

#ifdef __APPLE__
#include <libproc.h>
#include <stdatomic.h>
#endif

static void quit(void *user_data, nva_node button)
{
    (void)button;
    CHECK(nva_app_quit(*(nva_app *)user_data) == NVA_OK);
}

static int parts_asked;

/* The inspection asks for them after the turn, when only this call shows that the
   application is in use. */
static void parts(void *user_data, nva_value out)
{
    (void)out;
    CHECK_REFUSED(nva_app_destroy(*(nva_app *)user_data), NVA_ERROR_STATE);
    parts_asked++;
}

static nva_app app_with_a_button(nva_app *app)
{
    *app = test_app();
    nva_node window = nva_window_new(*app), button = nva_button_new(*app);
    CHECK(nva_button_set_id(button, "quit", NVA_STRLEN) == NVA_OK);
    CHECK(nva_button_set_text(button, "Quit", NVA_STRLEN) == NVA_OK);
    CHECK(nva_button_on_click(button, quit, app, NULL) == NVA_OK);
    nva_node column = nva_column_new(*app), host = nva_native_host_new(*app);
    CHECK(nva_native_host_set_parts(host, parts, app, NULL) == NVA_OK);
    CHECK(nva_node_append(column, button) == NVA_OK);
    CHECK(nva_node_append(column, host) == NVA_OK);
    CHECK(nva_node_append(window, column) == NVA_OK);
    return *app;
}

/* What another process would do. */
static void *inspect(void *user_data)
{
    static char answer[1 << 16];
    (void)user_data;
    socket_type connection = connect_to_inspect();
    ask(connection, "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tree\"}\n", answer, sizeof answer);
    CHECK(strstr(answer, "\"kind\":\"Button\"") != NULL);
    CHECK(strstr(answer, "\"text\":\"Quit\"") != NULL);
#if !defined GTK && !defined APPKIT
    /* The socket is that of the process, and those two have only one thread. */
    nva_app other;
    CHECK_REFUSED(test_run(app_with_a_button(&other)), NVA_ERROR_PLATFORM);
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

#ifdef __APPLE__

enum { REQUESTS = 500, LOOKERS = 2, HANDLES = 8 };

static atomic_int is_answered;

/* Looks at what the application has open beside the connection, as `lsof` does from
   another process. A handle that is closed just then breaks the connection that it
   belongs to, if there is another handle of it. With one for each request, the
   connection did not last for more than 11 of them. */
static void *look(void *connection)
{
    struct socket_fdinfo info;
    while (!atomic_load(&is_answered))
        for (int i = 1; i <= HANDLES; i++)
            proc_pidfdinfo(getpid(), *(int *)connection + i, PROC_PIDFDSOCKETINFO, &info,
                           sizeof info);
    return NULL;
}

static void *ask_while_others_look(void *user_data)
{
    static char answer[1 << 16];
    pthread_t lookers[LOOKERS];
    (void)user_data;
    int connection = connect_to_inspect();
    for (int i = 0; i < LOOKERS; i++)
        CHECK(pthread_create(&lookers[i], NULL, look, &connection) == 0);
    for (int i = 0; i < REQUESTS; i++) {
        ask(connection,
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"node\",\"params\":{\"target\":\"quit\"}}\n",
            answer, sizeof answer);
        CHECK(strstr(answer, "\"text\":\"Quit\"") != NULL);
    }
    atomic_store(&is_answered, 1);
    for (int i = 0; i < LOOKERS; i++)
        CHECK(pthread_join(lookers[i], NULL) == 0);
    ask(connection,
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"action\","
        "\"params\":{\"target\":\"quit\",\"action\":\"click\"}}\n",
        answer, sizeof answer);
    close_socket(connection);
    return NULL;
}

static void start_asking(void *user_data)
{
    CHECK(pthread_create(user_data, NULL, ask_while_others_look, NULL) == 0);
}

#endif

int main(void)
{
    nva_app app;
    pthread_t thread;
    make_place(address.sun_path, sizeof address.sun_path);

    /* Not unless the environment asks for it. */
    set_variable("NATIVANE_INSPECT", "");
    CHECK(nva_app_quit(app_with_a_button(&app)) == NVA_OK && test_run(app) == NVA_OK);
    CHECK(!exists(address.sun_path));

    /* One application after the other. */
    set_variable("NATIVANE_INSPECT", "1");
    for (int i = 0; i < 2; i++) {
        app_with_a_button(&app);
        CHECK(nva_app_post(app, start_inspecting, &thread, NULL) == NVA_OK);
        CHECK(test_run(app) == NVA_OK);
        CHECK(pthread_join(thread, NULL) == 0);
        CHECK(!exists(address.sun_path));
        CHECK(parts_asked > i);
    }

#ifdef __APPLE__
    app_with_a_button(&app);
    CHECK(nva_app_post(app, start_asking, &thread, NULL) == NVA_OK);
    CHECK(test_run(app) == NVA_OK);
    CHECK(pthread_join(thread, NULL) == 0);
#endif

    /* Where nobody else can be kept out, it does not start at all. */
    open_place_to_others();
    CHECK_REFUSED(test_run(app_with_a_button(&app)), NVA_ERROR_PLATFORM);
    CHECK(strstr(nva_last_error_message(), "inspection") != NULL);
    CHECK_REFUSED(nva_app_quit(app), NVA_ERROR_ENDED);

    remove_place();
    return 0;
}
