// Copying a text and pasting one.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class ClipboardTests
{
    public static void What_is_copied_is_pasted_later_and_once()
    {
        var found = new List<string>();
        Run(Pastes);
        Check.Lines(["a\nb\u00fc\ud83d\ude00", ""], found);

        IEnumerable Pastes(Ui ui)
        {
            ui.Window();
            ui.CopyText("a\r\nb\u00fc\ud83d\ude00");
            ui.PasteText(found.Add);
            Check.Equal(0, found.Count);
            foreach (var wait in Until(() => found.Count == 1))
            {
                yield return wait;
            }
            ui.CopyText("");
            var address = ui.State("before");
            ui.PasteText(address.Set);
            foreach (var wait in Until(() => address.Value != "before"))
            {
                yield return wait;
            }
            found.Add(address.Value);
            // Comes too late.
            ui.Quit();
            ui.PasteText(found.Add);
        }
    }

    public static void What_its_handler_throws_is_an_error_of_the_call()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Pastes, errors.Add);
        Check.Lines(["Ui.PasteText 0"], Places(errors, first));

        IEnumerable Pastes(Ui ui)
        {
            ui.Window();
            yield return null;
            first = Line(1);
            ui.PasteText(_ => throw new TimeoutException());
            foreach (var wait in Until(() => errors.Count == 1))
            {
                yield return wait;
            }
        }
    }
}
