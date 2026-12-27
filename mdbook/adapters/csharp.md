# C# Adapter

The C# adapter parses `.cs` files with `tree-sitter-c-sharp` and links xUnit, NUnit, and MSTest test methods to JUnit XML emitted by `dotnet test` (e.g. `JunitXml.TestLogger`).

#### `adapter.csharp.links`

`// r[verify <id>]`, `/// r[verify <id>]`, and `/* r[verify <id>] */` markers directly above a C# test method resolve the enclosing namespace and type hierarchy (`Namespace.Class`, with `+Nested` for nested types) and match `classname` and method `name` in JUnit XML, including parameterized `[Theory]`/`[InlineData]` and `[TestCase]` runs.

Default test attributes: `Fact`, `Theory`, `Test`, `TestCase`, `TestCaseSource`, `TestMethod`, `DataTestMethod` (optional `Attribute` suffix and namespace qualifiers are handled automatically; override via `test-attributes` in `[[source]]`).
