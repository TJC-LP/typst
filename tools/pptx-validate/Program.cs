// Validates PowerPoint decks against the Office 2019 schema with the Open
// XML SDK, and exits non-zero when any deck has a validation error: the
// errors that make PowerPoint offer to repair a file.
using DocumentFormat.OpenXml.Packaging;
using DocumentFormat.OpenXml.Validation;

if (args.Length == 0)
{
    Console.Error.WriteLine("usage: pptx-validate <deck.pptx> [more.pptx ...]");
    return 2;
}

var validator = new OpenXmlValidator(DocumentFormat.OpenXml.FileFormatVersions.Office2019);
var total = 0;
foreach (var path in args)
{
    using var doc = PresentationDocument.Open(path, false);
    var errors = validator.Validate(doc).ToList();
    Console.WriteLine($"{path}: {errors.Count} validation error(s)");
    foreach (var (error, index) in errors.Take(25).Select((e, i) => (e, i)))
        Console.WriteLine($"  [{index + 1}] {error.ErrorType} | {error.Part?.Uri} | {error.Path?.XPath} | {error.Description}");
    if (errors.Count > 25)
        Console.WriteLine($"  ... and {errors.Count - 25} more");
    total += errors.Count;
}
Console.WriteLine($"{args.Length} deck(s), {total} validation error(s)");
return total == 0 ? 0 : 1;
