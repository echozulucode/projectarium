Feature: Keeping the library current
  As a developer
  I want reliable refresh results
  So that I can trust the library when a drive disconnects

  Scenario Outline: Incomplete scan
    Given a root has known projects
    When a refresh is <interrupted>
    Then the known projects remain searchable as stale

    Examples:
      | interrupted |
      | canceled    |
      | offline     |

  Scenario: Manual refresh
    Given projects have been renamed, added and removed
    When a refresh succeeds
    Then the library reflects the current projects

  Scenario: Forced refresh
    Given an edit preserved the README size and modification time
    When the developer forces a refresh
    Then the new text replaces the old search result
