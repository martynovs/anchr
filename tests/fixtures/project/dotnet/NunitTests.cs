namespace Ledger.Nunit;

public class SettlementTests
{
    // r[verify dotnet.nunit.settlement]
    [Test]
    public void SettlesCleanly()
    {
        var total = 1 + 1;
        Assert.That(total, Is.EqualTo(2));
    }

    [TestCase(1)]
    [TestCase(2)]
    public void ValidatesBatchSize(int size)
    {
        Assert.That(size, Is.GreaterThan(0));
    }

    [Test]
    [Ignore("pending batch window")]
    public void IgnoredCase()
    {
        Assert.Pass();
    }

    [Test]
    public void FailingCase()
    {
        var total = 1 + 1;
        Assert.That(total, Is.EqualTo(3));
    }

    public class Nested
    {
        // r[verify dotnet.nunit.nested]
        [Test]
        public void DeepAuditCheck()
        {
            Assert.Pass();
        }
    }
}
