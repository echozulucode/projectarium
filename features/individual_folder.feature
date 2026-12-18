Feature: Include an individual folder as a project
  As a project owner
  I want to include a creative or document folder by choice
  So that I can find and preserve work without adding project files

  Scenario: Remember a folder without project markers
    Given a design folder contains artwork and a child project
    When I add the design folder as an individual project
    Then only the design folder appears in my library
    And it remains searchable after restarting

  Scenario: Keep independent memberships
    Given a project already appears through a scanned root
    When I also include it individually
    Then the library shows a single project
    And forgetting the individual entry leaves the root discovery intact

  Scenario: Refuse a folder inside a repository
    Given a folder belongs to a Git checkout
    When I try to include it as an individual folder project
    Then the library remains unchanged

  Scenario: Prevent accidental adoption of a replacement
    Given an individually included folder has been replaced
    When I refresh my library
    Then the previous project is unavailable
    And the replacement cannot be archived under the old identity

  Scenario: Preserve artwork without moving the original
    Given I have included an individual artwork folder
    When I confirm its full archive and restore a separate copy
    Then the restored artwork matches the original
    And forgetting the project leaves the original untouched

  Scenario: Find old creative work
    Given an individual project contains only artwork older than my threshold
    When I review older projects
    Then I see the artwork project with a file date
    And the artwork contents stay out of search

  Scenario: Share the selected project alone
    Given a scanned root also lists a child of my individual project
    When I share only the individual project with an assistant
    Then the assistant can see the selected project
    But cannot retrieve the child project separately
