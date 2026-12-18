Feature: Keep protected Windows locations out of the catalog
  As a developer choosing project roots
  I want sensitive locations excluded consistently
  So that broad selections cannot reveal unrelated data

  Scenario Outline: A valid repository in a protected location
    Given a valid repository lies under <location>
    When I select the repository directly
    Then the catalog refuses the location

    Examples:
      | location                   |
      | a Windows installation     |
      | another user profile       |
      | a credential directory     |
      | a managed application cache |

  Scenario: Overlapping roots do not bypass exclusions
    Given a protected folder is inside a selected root
    When I refresh all roots
    Then no project below the protected folder appears in search

  Scenario: A project named Windows
    Given an ordinary local workspace contains a project named Windows
    When I scan the workspace
    Then I can find the project
