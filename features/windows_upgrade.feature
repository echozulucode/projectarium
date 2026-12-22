Feature: Windows upgrade
  As a developer managing local projects
  I want to upgrade Projectarium without disturbing my library
  So that I can recover work I put aside before the upgrade

  Scenario: Continue reviewing projects
    Given a developer has configured a project library
    When the developer upgrades Projectarium
    Then the same library opens with the saved preferences
    And reviewing a project leaves its files untouched

  Scenario: Recover a checkout after an upgrade
    Given a developer has quarantined a checkout with a verified archive
    And the developer has upgraded Projectarium
    When the developer restores a separate copy from the archive
    Then the restored files match the original checkout
    And the checkout stays in quarantine

  Scenario: Return a retired checkout to its original location
    Given a checkout remains in quarantine after an upgrade
    And its original location is vacant
    When the developer confirms recovery
    Then the original checkout returns with its contents intact

  Scenario: Protect an unrelated folder
    Given the installation destination contains unrelated work
    When the developer attempts installation there
    Then installation stops without replacing the work

  @legacy
  Scenario Outline: Leave the current installation intact
    Given the developer has installed Projectarium
    And <condition>
    When the developer attempts an upgrade
    Then setup refuses to replace the installed files
    And the project library remains unchanged

    Examples:
      | condition                                         |
      | the desktop program is locked                     |
      | the command-line program has been replaced        |
      | the installer is older than the installed version |

  Scenario: Find the installed app in Windows
    When the developer installs Projectarium
    Then Projectarium can be opened from the Start menu
    And Windows lists its version under Installed apps

  @legacy
  Scenario: Uninstalling one copy leaves another copy's Start menu entry
    Given the developer has two installed copies of Projectarium
    When the developer uninstalls the copy that Windows does not list
    Then the Start menu entry still opens the other copy

  Scenario: Update the released app in its existing folder
    Given the developer installed the previous release in a custom folder
    When the developer applies the update
    Then the new desktop and command line replace their earlier versions
    And the Windows launcher keeps opening the same installation
    And the saved archives are unchanged

  Scenario: Keep recovery data after uninstalling
    Given the developer has a saved library with archives
    When the developer uninstalls Projectarium
    Then the program files are removed
    And the saved library and archives remain intact

  Scenario: An incomplete catalog backup lacks the original recovery key
    Given the developer has restored a catalog without its recovery key
    When the developer opens checkout history
    Then the quarantined checkout is unavailable for recovery
    But the developer can still restore a separate copy from the verified archive
